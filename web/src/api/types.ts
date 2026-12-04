export type Money = number;
export type UserId = number;
export type AccountId = number;
export type TransactionId = number;
export type CategoryId = number;
export type RuleId = number;
export type EnrollmentId = number;
export type SyncRunId = number;
export type Month = string;
export type IsoDate = string;
export type IsoDateTime = string;

export type Me = { id: UserId; name: string; email: string };

export type LoginRequest = { email: string; password: string };
export type CreateUserRequest = { name: string; email: string; password: string };

export type EnrollmentStatus = "Active" | "Disconnected";

export type Enrollment = {
  id: EnrollmentId;
  institution: string;
  owner: UserId;
  status: EnrollmentStatus;
  last_synced_at: IsoDateTime | null;
};

export type CreateEnrollmentRequest = {
  access_token: string;
  enrollment_id: string;
  institution: string;
};

export type SyncOutcome = "Running" | "Succeeded" | { Failed: { message: string } };

export type SyncRun = {
  id: SyncRunId;
  started_at: IsoDateTime;
  finished_at: IsoDateTime | null;
  outcome: SyncOutcome;
};

export type AccountType = "Depository" | "Credit";

export type Account = {
  id: AccountId;
  name: string;
  type: AccountType;
  last4: string;
  owner: UserId;
  balance: Money;
};

export type CategoryKind = "Expense" | "Income" | "Transfer";

export type Category = {
  id: CategoryId;
  name: string;
  kind: CategoryKind;
  group: string;
  color: string;
  archived: boolean;
};

export type NewCategory = Omit<Category, "id" | "archived">;
export type CategoryPatch = Partial<Omit<Category, "id">>;

export type TxStatus = "Pending" | "Posted";

export type Categorization =
  | "Uncategorized"
  | { Manual: { by: UserId } }
  | { Rule: { rule: RuleId } }
  | { Model: { confidence: number } };

export type Transaction = {
  id: TransactionId;
  account: AccountId;
  provider_id: string;
  date: IsoDate;
  amount: Money;
  status: TxStatus;
  merchant: string;
  description: string;
  provider_category: string | null;
  category: CategoryId | null;
  categorization: Categorization;
};

export type TransactionQuery = {
  month?: Month;
  category?: CategoryId;
  account?: AccountId;
  owner?: UserId;
  uncategorized?: boolean;
  q?: string;
  cursor?: string;
};

export type TransactionPage = {
  transactions: Transaction[];
  next_cursor: string | null;
};

export type UpdateTransactionRequest = {
  category_id: CategoryId;
  create_rule?: boolean;
};

export type RuleMatch =
  | { MerchantEquals: string }
  | { MerchantContains: string }
  | { DescriptionContains: string };

export type Rule = {
  id: RuleId;
  priority: number;
  matcher: RuleMatch;
  amount_min: Money | null;
  amount_max: Money | null;
  account: AccountId | null;
  category: CategoryId;
};

export type NewRule = Omit<Rule, "id">;

export type Pace =
  | "NoBudget"
  | "OnTrack"
  | { AtRisk: { projected_overspend: Money } }
  | "Over";

export type BudgetLine = {
  category: CategoryId;
  month: Month;
  assigned: Money;
  activity: Money;
  rollover: Money;
  available: Money;
  pace: Pace;
};

export type BudgetTotals = {
  assigned: Money;
  activity: Money;
  rollover: Money;
  available: Money;
};

export type Alert = { category: CategoryId; pace: Pace };

export type BudgetMonth = {
  month: Month;
  lines: BudgetLine[];
  totals: BudgetTotals;
  alerts: Alert[];
};

export type SetAssignedRequest = { assigned: Money };

export type CumulativeDay = {
  day: number;
  this_month: Money | null;
  last_month: Money | null;
};

export type CategorySpend = {
  category: CategoryId;
  spent: Money;
  assigned: Money;
};

export type Dashboard = {
  left_to_spend: Money;
  income: Money;
  spent: Money;
  cumulative_daily: CumulativeDay[];
  by_category: CategorySpend[];
  alerts: Alert[];
  needs_review_count: number;
  recent: Transaction[];
};

export type ApiErrorBody = { error: { code: string; message: string } };
