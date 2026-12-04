import { delay, http, HttpResponse, type PathParams } from "msw";
import type {
  Account,
  AssignRequest,
  BudgetMonth,
  Category,
  CreateCategoryRequest,
  CreateUserRequest,
  Dashboard,
  Enrollment,
  ErrorBody,
  LinkEnrollmentRequest,
  LoginRequest,
  Me,
  Owner,
  Rule,
  RuleInput,
  SyncRun,
  Transaction,
  TransactionPage,
  TransactionQuery,
  UpdateCategoryRequest,
  UpdateTransactionRequest,
} from "../api/generated";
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

type Reply<T> = T | ErrorBody;
type Id = { id: string };

function fail(status: number, code: string, message: string) {
  return HttpResponse.json<ErrorBody>({ error: { code, message } }, { status });
}

function noContent() {
  return new HttpResponse(null, { status: 204 });
}

function unauthenticated() {
  return state.users.length === 0
    ? fail(401, "setup_required", "Create your household to get started.")
    : fail(401, "unauthenticated", "Sign in to continue.");
}

function currentUser(): Me | undefined {
  return state.users.find((u) => u.id === state.session);
}

function currentOwner(): Owner {
  const me = currentUser() ?? state.users[0];
  return { id: me?.id ?? 1, name: me?.name ?? "" };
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

  http.post<PathParams, LoginRequest, Reply<Me>>("/api/auth/login", async ({ request }) => {
    const body = await request.json();
    const user = state.users.find((u) => u.email.toLowerCase() === body.email.toLowerCase());
    if (!user || state.passwords.get(user.email) !== body.password) {
      return fail(401, "invalid_credentials", "That email and password don't match.");
    }
    state.session = user.id;
    return HttpResponse.json(user);
  }),

  http.post("/api/auth/logout", () => {
    state.session = null;
    return noContent();
  }),

  http.post<PathParams, CreateUserRequest, Reply<Me>>("/api/users", async ({ request }) => {
    if (state.users.length > 0 && !currentUser()) {
      return fail(401, "unauthenticated", "A household already exists. Sign in instead.");
    }
    const body = await request.json();
    if (state.users.some((u) => u.email.toLowerCase() === body.email.toLowerCase())) {
      return fail(409, "conflict", "user already exists");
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

  http.get<PathParams, never, Reply<Me>>("/api/me", () => {
    const me = currentUser();
    return me ? HttpResponse.json(me) : unauthenticated();
  }),
  http.get<PathParams, never, Me[]>("/api/users", () => HttpResponse.json(state.users)),

  http.get<PathParams, never, Enrollment[]>("/api/enrollments", () => HttpResponse.json(state.enrollments)),
  http.post<PathParams, LinkEnrollmentRequest, Enrollment>("/api/enrollments", async ({ request }) => {
    const body = await request.json();
    const owner = currentOwner();
    const existing = state.enrollments.find(
      (e) => e.institution === body.institution && e.owner.id === owner.id,
    );
    if (existing) {
      existing.status = "active";
      existing.last_error = null;
      return HttpResponse.json(existing, { status: 201 });
    }
    const enrollment: Enrollment = {
      id: Math.max(0, ...state.enrollments.map((e) => e.id)) + 1,
      institution: body.institution,
      owner,
      status: "active",
      last_synced_at: null,
      last_error: null,
    };
    state.enrollments.push(enrollment);
    const account: Account = {
      id: Math.max(0, ...state.accounts.map((a) => a.id)) + 1,
      name: `${body.institution} Checking`,
      type: "depository",
      subtype: "checking",
      last4: String(1000 + enrollment.id * 37).slice(-4),
      institution: body.institution,
      owner,
      balance: null,
    };
    state.accounts.push(account);
    return HttpResponse.json(enrollment, { status: 201 });
  }),
  http.delete<Id>("/api/enrollments/:id", ({ params }) => {
    state.enrollments = state.enrollments.filter((e) => e.id !== Number(params.id));
    return noContent();
  }),
  http.post<PathParams, never, SyncRun>("/api/sync", () => {
    const now = new Date().toISOString();
    for (const e of state.enrollments) if (e.status === "active") e.last_synced_at = now;
    return HttpResponse.json({
      id: Date.now(),
      started_at: now,
      finished_at: now,
      outcome: "ok",
      added: 0,
      updated: 0,
      removed: 0,
      errors: [],
    });
  }),
  http.get<PathParams, never, Account[]>("/api/accounts", () => HttpResponse.json(state.accounts)),

  http.get<PathParams, never, TransactionPage>("/api/transactions", ({ request }) => {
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
  http.patch<Id, UpdateTransactionRequest, Reply<Transaction>>(
    "/api/transactions/:id",
    async ({ params, request }) => {
      const body = await request.json();
      const tx = state.transactions.find((t) => t.id === Number(params.id));
      if (!tx) return notFound("Transaction");
      tx.category = body.category_id;
      tx.categorization = { kind: "manual", category: body.category_id, by: currentOwner().id };
      tx.suggested_category = null;
      tx.transfer_account = null;
      if (body.create_rule === true) {
        addRule(state, {
          matcher: { type: "merchant_equals", value: tx.merchant },
          amount_min: null,
          amount_max: null,
          account: null,
          category: body.category_id,
        });
      }
      return HttpResponse.json(tx);
    },
  ),

  http.get<PathParams, never, Category[]>("/api/categories", () => HttpResponse.json(state.categories)),
  http.post<PathParams, CreateCategoryRequest, Reply<Category>>("/api/categories", async ({ request }) => {
    const body = await request.json();
    if (state.categories.some((c) => c.name.toLowerCase() === body.name.toLowerCase())) {
      return fail(409, "conflict", "category already exists");
    }
    const category: Category = { ...body, id: Math.max(0, ...state.categories.map((c) => c.id)) + 1, archived: false };
    state.categories.push(category);
    return HttpResponse.json(category, { status: 201 });
  }),
  http.patch<Id, UpdateCategoryRequest, Reply<Category>>("/api/categories/:id", async ({ params, request }) => {
    const body = await request.json();
    const category = state.categories.find((c) => c.id === Number(params.id));
    if (!category) return notFound("Category");
    Object.assign(category, body);
    return HttpResponse.json(category);
  }),

  http.get<PathParams, never, Rule[]>("/api/rules", () =>
    HttpResponse.json([...state.rules].sort((a, b) => a.priority - b.priority)),
  ),
  http.post<PathParams, RuleInput, Transaction[]>("/api/rules/preview", async ({ request }) => {
    const body = await request.json();
    return HttpResponse.json(state.transactions.filter((tx) => ruleMatches(body, tx)).slice(0, 200));
  }),
  http.post<PathParams, RuleInput, Rule>("/api/rules", async ({ request }) => {
    const body = await request.json();
    return HttpResponse.json(addRule(state, body), { status: 201 });
  }),
  http.patch<Id, RuleInput, Reply<Rule>>("/api/rules/:id", async ({ params, request }) => {
    const body = await request.json();
    const rule = state.rules.find((r) => r.id === Number(params.id));
    if (!rule) return notFound("Rule");
    Object.assign(rule, { ...body, priority: body.priority ?? rule.priority });
    return HttpResponse.json(rule);
  }),
  http.delete<Id>("/api/rules/:id", ({ params }) => {
    state.rules = state.rules.filter((r) => r.id !== Number(params.id));
    return noContent();
  }),

  http.get<PathParams, never, BudgetMonth>("/api/budget", ({ request }) => {
    const month = new URL(request.url).searchParams.get("month") ?? state.today.toISOString().slice(0, 7);
    return HttpResponse.json(budgetMonth(state, month));
  }),
  http.put<{ month: string; category: string }, AssignRequest, Reply<BudgetMonth>>(
    "/api/budget/:month/:category",
    async ({ params, request }) => {
      const body = await request.json();
      const category = Number(params.category);
      if (!state.categories.some((c) => c.id === category)) return notFound("Category");
      state.assignments.set(assignmentKey(category, params.month), body.assigned);
      return HttpResponse.json(budgetMonth(state, params.month));
    },
  ),
  http.post<{ month: string }, never, BudgetMonth>("/api/budget/:month/apply-suggestions", ({ params }) => {
    applySuggestions(state, params.month);
    return HttpResponse.json(budgetMonth(state, params.month));
  }),

  http.get<PathParams, never, Dashboard>("/api/dashboard", ({ request }) => {
    const p = new URL(request.url).searchParams;
    const month = p.get("month") ?? state.today.toISOString().slice(0, 7);
    return HttpResponse.json(dashboard(state, month, numberParam(p.get("owner"))));
  }),
];
