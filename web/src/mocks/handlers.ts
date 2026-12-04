import { delay, http, HttpResponse } from "msw";
import type {
  Category,
  CategoryPatch,
  CreateEnrollmentRequest,
  CreateUserRequest,
  Enrollment,
  LoginRequest,
  Me,
  NewCategory,
  NewRule,
  SetAssignedRequest,
  TransactionQuery,
  UpdateTransactionRequest,
} from "../api/types";
import { assignmentKey } from "./fixtures";
import {
  addRule,
  applySuggestions,
  budgetMonth,
  createState,
  dashboard,
  listTransactions,
  ruleMatches,
  type MockState,
} from "./db";

let state: MockState = createState();
let latency = 0;

export function resetMockState(options: Parameters<typeof createState>[0] = {}): MockState {
  state = createState(options);
  return state;
}

export function setMockLatency(ms: number): void {
  latency = ms;
}

function fail(status: number, code: string, message: string) {
  return HttpResponse.json({ error: { code, message } }, { status });
}

function unauthenticated() {
  return state.users.length === 0
    ? fail(401, "setup_required", "Create your household to get started.")
    : fail(401, "unauthenticated", "Sign in to continue.");
}

function currentUser(): Me | undefined {
  return state.users.find((u) => u.id === state.session);
}

function numberParam(value: string | null): number | undefined {
  return value === null || value === "" ? undefined : Number(value);
}

function notFound(what: string) {
  return fail(404, "not_found", `${what} not found.`);
}

export const handlers = [
  http.all("/api/*", async () => {
    if (latency > 0) await delay(latency);
  }),

  http.post("/api/auth/login", async ({ request }) => {
    const body = (await request.json()) as LoginRequest;
    const user = state.users.find((u) => u.email.toLowerCase() === body.email.toLowerCase());
    if (!user || state.passwords.get(user.email) !== body.password) {
      return fail(401, "invalid_credentials", "That email and password don't match.");
    }
    state.session = user.id;
    return HttpResponse.json(user);
  }),

  http.post("/api/auth/logout", () => {
    state.session = null;
    return new HttpResponse(null, { status: 204 });
  }),

  http.post("/api/users", async ({ request }) => {
    if (state.users.length > 0 && !currentUser()) {
      return fail(403, "forbidden", "A household already exists. Sign in instead.");
    }
    if (state.users.length >= 2) {
      return fail(409, "household_full", "This household already has two people.");
    }
    const body = (await request.json()) as CreateUserRequest;
    if (state.users.some((u) => u.email.toLowerCase() === body.email.toLowerCase())) {
      return fail(409, "email_taken", "Someone already uses that email.");
    }
    const user: Me = { id: Math.max(0, ...state.users.map((u) => u.id)) + 1, name: body.name, email: body.email };
    state.users.push(user);
    state.passwords.set(user.email, body.password);
    if (state.session === null) state.session = user.id;
    return HttpResponse.json(user, { status: 201 });
  }),

  http.all("/api/*", () => {
    if (!currentUser()) return unauthenticated();
    return undefined;
  }),

  http.get("/api/me", () => HttpResponse.json(currentUser())),
  http.get("/api/users", () => HttpResponse.json(state.users)),

  http.get("/api/enrollments", () => HttpResponse.json(state.enrollments)),
  http.post("/api/enrollments", async ({ request }) => {
    const body = (await request.json()) as CreateEnrollmentRequest;
    const owner = state.session ?? 1;
    const existing = state.enrollments.find(
      (e) => e.institution === body.institution && e.owner === owner,
    );
    if (existing) {
      existing.status = "Active";
      return HttpResponse.json(existing);
    }
    const enrollment: Enrollment = {
      id: Math.max(0, ...state.enrollments.map((e) => e.id)) + 1,
      institution: body.institution,
      owner,
      status: "Active",
      last_synced_at: null,
    };
    state.enrollments.push(enrollment);
    state.accounts.push({
      id: Math.max(0, ...state.accounts.map((a) => a.id)) + 1,
      name: `${body.institution} Checking`,
      type: "Depository",
      last4: String(1000 + enrollment.id * 37).slice(-4),
      owner,
      balance: 250000,
    });
    return HttpResponse.json(enrollment, { status: 201 });
  }),
  http.delete("/api/enrollments/:id", ({ params }) => {
    state.enrollments = state.enrollments.filter((e) => e.id !== Number(params.id));
    return new HttpResponse(null, { status: 204 });
  }),
  http.post("/api/sync", () => {
    const now = new Date().toISOString();
    for (const e of state.enrollments) if (e.status === "Active") e.last_synced_at = now;
    return HttpResponse.json({ id: Date.now(), started_at: now, finished_at: now, outcome: "Succeeded" });
  }),
  http.get("/api/accounts", () => HttpResponse.json(state.accounts)),

  http.get("/api/transactions", ({ request }) => {
    const p = new URL(request.url).searchParams;
    const query: TransactionQuery = {};
    const month = p.get("month");
    const category = numberParam(p.get("category"));
    const account = numberParam(p.get("account"));
    const owner = numberParam(p.get("owner"));
    const q = p.get("q");
    const cursor = p.get("cursor");
    if (month) query.month = month;
    if (category !== undefined) query.category = category;
    if (account !== undefined) query.account = account;
    if (owner !== undefined) query.owner = owner;
    if (p.get("uncategorized") === "true") query.uncategorized = true;
    if (q) query.q = q;
    if (cursor) query.cursor = cursor;
    return HttpResponse.json(listTransactions(state, query));
  }),
  http.patch("/api/transactions/:id", async ({ params, request }) => {
    const body = (await request.json()) as UpdateTransactionRequest;
    const tx = state.transactions.find((t) => t.id === Number(params.id));
    if (!tx) return notFound("Transaction");
    tx.category = body.category_id;
    tx.categorization = { Manual: { by: state.session ?? 1 } };
    if (body.create_rule === true) {
      addRule(state, {
        matcher: { MerchantEquals: tx.merchant },
        amount_min: null,
        amount_max: null,
        account: null,
        category: body.category_id,
      });
    }
    return HttpResponse.json(tx);
  }),

  http.get("/api/categories", () => HttpResponse.json(state.categories)),
  http.post("/api/categories", async ({ request }) => {
    const body = (await request.json()) as NewCategory;
    if (state.categories.some((c) => c.name.toLowerCase() === body.name.toLowerCase())) {
      return fail(409, "name_taken", `A category named ${body.name} already exists.`);
    }
    const category: Category = { ...body, id: Math.max(0, ...state.categories.map((c) => c.id)) + 1, archived: false };
    state.categories.push(category);
    return HttpResponse.json(category, { status: 201 });
  }),
  http.patch("/api/categories/:id", async ({ params, request }) => {
    const body = (await request.json()) as CategoryPatch;
    const category = state.categories.find((c) => c.id === Number(params.id));
    if (!category) return notFound("Category");
    Object.assign(category, body);
    return HttpResponse.json(category);
  }),

  http.get("/api/rules", () => HttpResponse.json([...state.rules].sort((a, b) => a.priority - b.priority))),
  http.post("/api/rules/preview", async ({ request }) => {
    const body = (await request.json()) as NewRule;
    return HttpResponse.json(state.transactions.filter((tx) => ruleMatches(body, tx)).slice(0, 50));
  }),
  http.post("/api/rules", async ({ request }) => {
    const body = (await request.json()) as NewRule;
    return HttpResponse.json(addRule(state, body), { status: 201 });
  }),
  http.patch("/api/rules/:id", async ({ params, request }) => {
    const body = (await request.json()) as NewRule;
    const rule = state.rules.find((r) => r.id === Number(params.id));
    if (!rule) return notFound("Rule");
    Object.assign(rule, body);
    return HttpResponse.json(rule);
  }),
  http.delete("/api/rules/:id", ({ params }) => {
    state.rules = state.rules.filter((r) => r.id !== Number(params.id));
    return new HttpResponse(null, { status: 204 });
  }),

  http.get("/api/budget", ({ request }) => {
    const month = new URL(request.url).searchParams.get("month");
    if (!month) return fail(400, "bad_request", "month is required.");
    return HttpResponse.json(budgetMonth(state, month));
  }),
  http.put("/api/budget/:month/:category", async ({ params, request }) => {
    const body = (await request.json()) as SetAssignedRequest;
    const month = String(params.month);
    const category = Number(params.category);
    state.assignments.set(assignmentKey(category, month), body.assigned);
    const line = budgetMonth(state, month).lines.find((l) => l.category === category);
    return line ? HttpResponse.json(line) : notFound("Category");
  }),
  http.post("/api/budget/:month/apply-suggestions", ({ params }) => {
    const month = String(params.month);
    applySuggestions(state, month);
    return HttpResponse.json(budgetMonth(state, month));
  }),

  http.get("/api/dashboard", ({ request }) => {
    const p = new URL(request.url).searchParams;
    const month = p.get("month");
    if (!month) return fail(400, "bad_request", "month is required.");
    return HttpResponse.json(dashboard(state, month, numberParam(p.get("owner"))));
  }),
];
