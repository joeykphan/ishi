import type {
  Alert,
  BudgetLine,
  BudgetMonth,
  CategoryId,
  CumulativeDay,
  Dashboard,
  Month,
  NewRule,
  Pace,
  Rule,
  Transaction,
  TransactionPage,
  TransactionQuery,
  UserId,
} from "../api/types";
import { addMonths, daysInMonth, monthOf } from "../lib/month";
import { assignmentKey, createFixtures, type Fixtures } from "./fixtures";

export type MockState = Fixtures & { session: UserId | null; today: Date };

export function createState({
  today = new Date(),
  session = 1,
}: { today?: Date; session?: UserId | null } = {}): MockState {
  return { ...createFixtures(today), session, today };
}

const PAGE_SIZE = 50;

function monthOfDate(date: string): Month {
  return date.slice(0, 7);
}

function ownerOf(state: MockState, tx: Transaction): UserId | undefined {
  return state.accounts.find((a) => a.id === tx.account)?.owner;
}

export function listTransactions(state: MockState, q: TransactionQuery): TransactionPage {
  const text = q.q?.toLowerCase();
  const matches = state.transactions.filter(
    (tx) =>
      (q.month === undefined || monthOfDate(tx.date) === q.month) &&
      (q.category === undefined || tx.category === q.category) &&
      (q.account === undefined || tx.account === q.account) &&
      (q.owner === undefined || ownerOf(state, tx) === q.owner) &&
      (q.uncategorized !== true || tx.categorization === "Uncategorized") &&
      (text === undefined ||
        tx.merchant.toLowerCase().includes(text) ||
        tx.description.toLowerCase().includes(text)),
  );
  const start = q.cursor === undefined ? 0 : Number(q.cursor);
  const end = start + PAGE_SIZE;
  return {
    transactions: matches.slice(start, end),
    next_cursor: end < matches.length ? String(end) : null,
  };
}

export function ruleMatches(rule: NewRule, tx: Transaction): boolean {
  const m = rule.matcher;
  const textMatch =
    "MerchantEquals" in m
      ? tx.merchant.toLowerCase() === m.MerchantEquals.toLowerCase()
      : "MerchantContains" in m
        ? tx.merchant.toLowerCase().includes(m.MerchantContains.toLowerCase())
        : tx.description.toLowerCase().includes(m.DescriptionContains.toLowerCase());
  const spend = Math.abs(tx.amount);
  return (
    textMatch &&
    (rule.amount_min === null || spend >= rule.amount_min) &&
    (rule.amount_max === null || spend <= rule.amount_max) &&
    (rule.account === null || rule.account === tx.account)
  );
}

export function addRule(state: MockState, rule: Omit<NewRule, "priority"> & { priority?: number }): Rule {
  const created: Rule = {
    ...rule,
    priority: rule.priority ?? Math.max(0, ...state.rules.map((r) => r.priority)) + 1,
    id: Math.max(0, ...state.rules.map((r) => r.id)) + 1,
  };
  state.rules.push(created);
  for (const tx of state.transactions) {
    if (tx.categorization !== "Uncategorized" && !("Model" in tx.categorization)) continue;
    if (!ruleMatches(created, tx)) continue;
    tx.category = created.category;
    tx.categorization = { Rule: { rule: created.id } };
  }
  return created;
}

function expenseCategories(state: MockState): CategoryId[] {
  return state.categories.filter((c) => c.kind === "Expense" && !c.archived).map((c) => c.id);
}

function activity(state: MockState, category: CategoryId, month: Month): number {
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

function budgetLine(state: MockState, category: CategoryId, month: Month): BudgetLine {
  const rollover =
    month <= earliestMonth(state) ? 0 : budgetLine(state, category, addMonths(month, -1)).available;
  const assigned = state.assignments.get(assignmentKey(category, month)) ?? 0;
  const act = activity(state, category, month);
  const available = rollover + assigned + act;
  return { category, month, assigned, activity: act, rollover, available, pace: pace(state, month, rollover + assigned, act, available) };
}

function pace(state: MockState, month: Month, budget: number, act: number, available: number): Pace {
  if (available < 0) return "Over";
  if (budget <= 0) return "NoBudget";
  if (month !== monthOf(state.today)) return "OnTrack";
  const projected = Math.round((-act / state.today.getDate()) * daysInMonth(month));
  return projected > budget ? { AtRisk: { projected_overspend: projected - budget } } : "OnTrack";
}

function alertsFrom(lines: BudgetLine[]): Alert[] {
  return lines
    .filter((l) => l.pace === "Over" || (typeof l.pace === "object" && "AtRisk" in l.pace))
    .map((l) => ({ category: l.category, pace: l.pace }));
}

export function budgetMonth(state: MockState, month: Month): BudgetMonth {
  const lines = expenseCategories(state).map((c) => budgetLine(state, c, month));
  const sum = (pick: (l: BudgetLine) => number) => lines.reduce((s, l) => s + pick(l), 0);
  return {
    month,
    lines,
    totals: {
      assigned: sum((l) => l.assigned),
      activity: sum((l) => l.activity),
      rollover: sum((l) => l.rollover),
      available: sum((l) => l.available),
    },
    alerts: alertsFrom(lines),
  };
}

export function applySuggestions(state: MockState, month: Month): void {
  for (const category of expenseCategories(state)) {
    const history: number[] = [];
    for (let back = 1; back <= 6; back++) {
      const spent = -activity(state, category, addMonths(month, -back));
      if (spent > 0) history.push(spent);
    }
    if (history.length < 2) continue;
    history.sort((a, b) => a - b);
    const mid = Math.floor(history.length / 2);
    const median =
      history.length % 2 === 0 ? ((history[mid - 1] ?? 0) + (history[mid] ?? 0)) / 2 : (history[mid] ?? 0);
    state.assignments.set(assignmentKey(category, month), Math.ceil(median / 500) * 500);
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

  const cumulative: CumulativeDay[] = [];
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
  const income = inMonth
    .filter((tx) => state.categories.some((c) => c.id === tx.category && c.kind === "Income"))
    .reduce((s, tx) => s + tx.amount, 0);
  const spent = thisDays.reduce((s, d) => s + d, 0);
  const by_category = budget.lines.map((l) => ({
    category: l.category,
    assigned: l.assigned,
    spent: -inMonth.filter((tx) => tx.category === l.category).reduce((s, tx) => s + tx.amount, 0),
  }));

  return {
    left_to_spend: budget.totals.assigned - spent,
    income,
    spent,
    cumulative_daily: cumulative,
    by_category,
    alerts: budget.alerts,
    needs_review_count: inMonth.filter((tx) => tx.categorization === "Uncategorized").length,
    recent: inMonth.slice(0, 8),
  };
}
