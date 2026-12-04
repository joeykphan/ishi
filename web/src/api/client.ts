import type {
  Account,
  BudgetMonth,
  Category,
  CategoryId,
  CreateCategoryRequest,
  CreateUserRequest,
  Dashboard,
  Enrollment,
  EnrollmentId,
  LinkEnrollmentRequest,
  LoginRequest,
  Me,
  Money,
  Month,
  Rule,
  RuleId,
  RuleInput,
  SyncRun,
  Transaction,
  TransactionId,
  TransactionPage,
  TransactionQuery,
  UpdateCategoryRequest,
  UpdateTransactionRequest,
  UserId,
} from "./generated";

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor({ status, code, message }: { status: number; code: string; message: string }) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
  }
}

function isErrorBody(value: unknown): value is { error: { code: string; message: string } } {
  if (typeof value !== "object" || value === null || !("error" in value)) return false;
  const error: unknown = value.error;
  return (
    typeof error === "object" &&
    error !== null &&
    "code" in error &&
    typeof error.code === "string" &&
    "message" in error &&
    typeof error.message === "string"
  );
}

async function parseError(response: Response): Promise<ApiError> {
  const body: unknown = await response.json().catch(() => null);
  if (isErrorBody(body)) {
    return new ApiError({ status: response.status, ...body.error });
  }
  return new ApiError({
    status: response.status,
    code: "http_error",
    message: response.statusText || `Request failed with status ${response.status}`,
  });
}

type Method = "GET" | "POST" | "PATCH" | "PUT" | "DELETE";

async function request<T>(method: Method, path: string, body?: unknown): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`/api${path}`, {
      method,
      credentials: "same-origin",
      headers: body === undefined ? {} : { "Content-Type": "application/json" },
      body: body === undefined ? null : JSON.stringify(body),
    });
  } catch {
    throw new ApiError({ status: 0, code: "network", message: "Can't reach the Hearth server." });
  }
  if (!response.ok) throw await parseError(response);
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  return (text === "" ? undefined : JSON.parse(text)) as T;
}

function query(params: Record<string, string | number | boolean | undefined>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== "") search.set(key, String(value));
  }
  const text = search.toString();
  return text === "" ? "" : `?${text}`;
}

export const api = {
  login: (body: LoginRequest) => request<Me>("POST", "/auth/login", body),
  logout: () => request<undefined>("POST", "/auth/logout"),
  me: () => request<Me>("GET", "/me"),
  users: () => request<Me[]>("GET", "/users"),
  createUser: (body: CreateUserRequest) => request<Me>("POST", "/users", body),

  enrollments: () => request<Enrollment[]>("GET", "/enrollments"),
  createEnrollment: (body: LinkEnrollmentRequest) =>
    request<Enrollment>("POST", "/enrollments", body),
  deleteEnrollment: (id: EnrollmentId) => request<undefined>("DELETE", `/enrollments/${id}`),
  sync: () => request<SyncRun>("POST", "/sync"),
  accounts: () => request<Account[]>("GET", "/accounts"),

  transactions: (filter: TransactionQuery) =>
    request<TransactionPage>("GET", `/transactions${query(filter)}`),
  updateTransaction: (id: TransactionId, body: UpdateTransactionRequest) =>
    request<Transaction>("PATCH", `/transactions/${id}`, body),

  categories: () => request<Category[]>("GET", "/categories"),
  createCategory: (body: CreateCategoryRequest) => request<Category>("POST", "/categories", body),
  updateCategory: (id: CategoryId, body: UpdateCategoryRequest) =>
    request<Category>("PATCH", `/categories/${id}`, body),

  rules: () => request<Rule[]>("GET", "/rules"),
  createRule: (body: RuleInput) => request<Rule>("POST", "/rules", body),
  updateRule: (id: RuleId, body: RuleInput) => request<Rule>("PATCH", `/rules/${id}`, body),
  deleteRule: (id: RuleId) => request<undefined>("DELETE", `/rules/${id}`),
  previewRule: (body: RuleInput) => request<Transaction[]>("POST", "/rules/preview", body),

  budget: (month: Month) => request<BudgetMonth>("GET", `/budget${query({ month })}`),
  setAssigned: ({ month, category, assigned }: { month: Month; category: CategoryId; assigned: Money }) =>
    request<BudgetMonth>("PUT", `/budget/${month}/${category}`, { assigned }),
  applySuggestions: (month: Month) =>
    request<BudgetMonth>("POST", `/budget/${month}/apply-suggestions`),

  dashboard: ({ month, owner }: { month: Month; owner: UserId | undefined }) =>
    request<Dashboard>("GET", `/dashboard${query({ month, owner })}`),
};
