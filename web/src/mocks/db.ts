import type {
  Alert,
  BudgetLineView,
  BudgetMonth,
  CategoryId,
  CategorySpend,
  DailyPoint,
  Dashboard,
  Money,
  Month,
  Pace,
  Rule,
  RuleInput,
  Transaction,
  TransactionPage,
  TransactionQuery,
  UserId,
} from "../api/generated";
import { addMonths, daysInMonth, monthOf } from "../lib/month";
import { assignmentKey, createFixtures, type Fixtures } from "./fixtures";

export type MockState = Fixtures & { session: UserId | null; today: Date };

export function createState({
  today = new Date(),
  session = 1,
}: { today?: Date; session?: UserId | null } = {}): MockState {
  return { ...createFixtures(today), session, today };
}

const PAGE_SIZE = 100;

function monthOfDate(date: string): Month {
  return date.slice(0, 7);
}

function ownerOf(state: MockState, tx: Transaction): UserId | undefined {
  return state.accounts.find((a) => a.id === tx.account)?.owner.id;
}

export function listTransactions(state: MockState, q: TransactionQuery): TransactionPage {
  const text = q.q?.toLowerCase();
  const matches = state.transactions.filter(
    (tx) =>
      (q.month === undefined || monthOfDate(tx.date) === q.month) &&
      (q.category === undefined || tx.category === q.category) &&
      (q.account === undefined || tx.account === q.account) &&
      (q.owner === undefined || ownerOf(state, tx) === q.owner) &&
      (q.uncategorized !== true || tx.categorization.kind === "uncategorized") &&
      (text === undefined ||
        tx.merchant.toLowerCase().includes(text) ||
        tx.description.toLowerCase().includes(text)),
  );
  const start = q.cursor === undefined ? 0 : Number(q.cursor);
  const end = start + PAGE_SIZE;
  return {
    items: matches.slice(start, end),
    next_cursor: end < matches.length ? String(end) : null,
  };
}

function textMatches(rule: RuleInput, tx: Transaction): boolean {
  const value = rule.matcher.value.toLowerCase();
  switch (rule.matcher.type) {
    case "merchant_equals":
      return tx.merchant.toLowerCase() === value;
    case "merchant_contains":
      return tx.merchant.toLowerCase().includes(value);
    case "description_contains":
      return tx.description.toLowerCase().includes(value);
  }
}

export function ruleMatches(rule: RuleInput, tx: Transaction): boolean {
  const spend = Math.abs(tx.amount);
  return (
    textMatches(rule, tx) &&
    (rule.amount_min === null || spend >= rule.amount_min) &&
    (rule.amount_max === null || spend <= rule.amount_max) &&
    (rule.account === null || rule.account === tx.account)
  );
}

export function addRule(state: MockState, rule: RuleInput): Rule {
  const created: Rule = {
    ...rule,
    priority: rule.priority ?? Math.max(0, ...state.rules.map((r) => r.priority)) + 1,
    id: Math.max(0, ...state.rules.map((r) => r.id)) + 1,
  };
  state.rules.push(created);
  for (const tx of state.transactions) {
    const { kind } = tx.categorization;
    if (kind !== "uncategorized" && kind !== "model" && kind !== "provider") continue;
    if (!ruleMatches(created, tx)) continue;
    tx.category = created.category;
    tx.categorization = { kind: "rule", category: created.category, rule: created.id };
    tx.suggested_category = null;
  }
  return created;
}

function expenseCategories(state: MockState): CategoryId[] {
  return state.categories.filter((c) => c.kind === "expense" && !c.archived).map((c) => c.id);
}

function activity(state: MockState, category: CategoryId, month: Month): Money {
  return state.transactions
    .filter((tx) => tx.category === category && monthOfDate(tx.date) === month)
    .reduce((sum, tx) => sum + tx.amount, 0);
}

function earliestMonth(state: MockState): Month {
  return state.transactions.reduce((min, tx) => {
    const m = monthOfDate(tx.date);
    return m < min ? m : min;
  }, monthOf(state.today));
}

function suggestion(state: MockState, category: CategoryId, month: Month): Money | null {
  const history: number[] = [];
  for (let back = 1; back <= 6; back++) {
    const spent = -activity(state, category, addMonths(month, -back));
    if (spent > 0) history.push(spent);
  }
  if (history.length < 2) return null;
  history.sort((a, b) => a - b);
  const mid = Math.floor(history.length / 2);
  const median =
    history.length % 2 === 0 ? ((history[mid - 1] ?? 0) + (history[mid] ?? 0)) / 2 : (history[mid] ?? 0);
  return Math.ceil(median / 500) * 500;
}

function pace(state: MockState, month: Month, budget: Money, spent: Money, available: Money): Pace {
  if (budget === 0) return { kind: "no_budget" };
  if (available < 0) return { kind: "over" };
  if (month !== monthOf(state.today)) return { kind: "on_track" };
  const projected = Math.round((spent / state.today.getDate()) * daysInMonth(month));
  return projected > budget
    ? { kind: "at_risk", projected_overspend: projected - budget }
    : { kind: "on_track" };
}

function budgetLine(state: MockState, category: CategoryId, month: Month): BudgetLineView {
  const rollover =
    month <= earliestMonth(state) ? 0 : budgetLine(state, category, addMonths(month, -1)).available;
  const assigned = state.assignments.get(assignmentKey(category, month)) ?? 0;
  const act = activity(state, category, month);
  const available = rollover + assigned + act;
  return {
    category,
    month,
    assigned,
    activity: act,
    rollover,
    available,
    pace: pace(state, month, rollover + assigned, -act, available),
    suggested: suggestion(state, category, month),
  };
}

function alertsFrom(lines: BudgetLineView[]): Alert[] {
  return lines.flatMap((l): Alert[] => {
    switch (l.pace.kind) {
      case "over":
        return [{ category: l.category, kind: "over", overspent: -l.available }];
      case "at_risk":
        return [{ category: l.category, kind: "at_risk", projected_overspend: l.pace.projected_overspend }];
      case "no_budget":
      case "on_track":
        return [];
    }
  });
}

function incomeFor(state: MockState, month: Month, owner: UserId | undefined): Money {
  return state.transactions
    .filter(
      (tx) =>
        monthOfDate(tx.date) === month &&
        (owner === undefined || ownerOf(state, tx) === owner) &&
        state.categories.some((c) => c.id === tx.category && c.kind === "income"),
    )
    .reduce((s, tx) => s + tx.amount, 0);
}

export function budgetMonth(state: MockState, month: Month): BudgetMonth {
  const lines = expenseCategories(state).map((c) => budgetLine(state, c, month));
  const sum = (pick: (l: BudgetLineView) => number) => lines.reduce((s, l) => s + pick(l), 0);
  return {
    month,
    lines,
    totals: {
      assigned: sum((l) => l.assigned),
      activity: sum((l) => l.activity),
      rollover: sum((l) => l.rollover),
      available: sum((l) => l.available),
      income: incomeFor(state, month, undefined),
    },
    alerts: alertsFrom(lines),
  };
}

export function applySuggestions(state: MockState, month: Month): void {
  for (const line of budgetMonth(state, month).lines) {
    if (line.suggested !== null && line.assigned === 0) {
      state.assignments.set(assignmentKey(line.category, month), line.suggested);
    }
  }
}

function spendingByDay(state: MockState, month: Month, owner: UserId | undefined): number[] {
  const expense = new Set(expenseCategories(state));
  const days = new Array<number>(daysInMonth(month) + 1).fill(0);
  for (const tx of state.transactions) {
    if (monthOfDate(tx.date) !== month) continue;
    if (owner !== undefined && ownerOf(state, tx) !== owner) continue;
    const counts = tx.category === null ? tx.amount < 0 : expense.has(tx.category);
    if (!counts) continue;
    const day = Number(tx.date.slice(8, 10));
    days[day] = (days[day] ?? 0) - tx.amount;
  }
  return days;
}

export function dashboard(state: MockState, month: Month, owner: UserId | undefined): Dashboard {
  const budget = budgetMonth(state, month);
  const thisDays = spendingByDay(state, month, owner);
  const lastDays = spendingByDay(state, addMonths(month, -1), owner);
  const currentDay = monthOf(state.today) === month ? state.today.getDate() : Infinity;

  const cumulative: DailyPoint[] = [];
  let thisTotal = 0;
  let lastTotal = 0;
  for (let day = 1; day <= daysInMonth(month); day++) {
    thisTotal += thisDays[day] ?? 0;
    lastTotal += lastDays[day] ?? 0;
    cumulative.push({
      day,
      this_month: day <= currentDay ? thisTotal : null,
      last_month: day < lastDays.length ? lastTotal : null,
    });
  }

  const ownerTx = (tx: Transaction) => owner === undefined || ownerOf(state, tx) === owner;
  const inMonth = state.transactions.filter((tx) => monthOfDate(tx.date) === month && ownerTx(tx));
  const spent = thisDays.reduce((s, d) => s + d, 0);
  const by_category = budget.lines.map(
    (l): CategorySpend => ({
      category: l.category,
      assigned: l.assigned,
      available: l.available,
      pace: l.pace,
      spent: -inMonth.filter((tx) => tx.category === l.category).reduce((s, tx) => s + tx.amount, 0),
    }),
  );
  const budgeted = budget.lines.reduce((s, l) => s + l.rollover + l.assigned, 0);

  return {
    month,
    left_to_spend: budgeted - spent,
    income: incomeFor(state, month, owner),
    spent,
    cumulative_daily: cumulative,
    by_category,
    alerts: budget.alerts,
    needs_review_count: state.transactions.filter(
      (tx) => ownerTx(tx) && tx.categorization.kind === "uncategorized",
    ).length,
    recent: inMonth.slice(0, 10),
  };
}
