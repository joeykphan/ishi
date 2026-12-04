import type {
  Account,
  Categorization,
  Category,
  CategoryId,
  Enrollment,
  Me,
  Month,
  Rule,
  Transaction,
} from "../api/types";
import { addMonths, daysInMonth, monthOf } from "../lib/month";

export type Fixtures = {
  users: Me[];
  passwords: Map<string, string>;
  enrollments: Enrollment[];
  accounts: Account[];
  categories: Category[];
  rules: Rule[];
  transactions: Transaction[];
  assignments: Map<string, number>;
};

export const MOCK_PASSWORD = "hearth";

export const users: Me[] = [
  { id: 1, name: "Alex", email: "alex@hearth.test" },
  { id: 2, name: "Sam", email: "sam@hearth.test" },
];

export const categories: Category[] = [
  { id: 1, name: "Housing", kind: "Expense", group: "Essentials", color: "#6a4ce2", archived: false },
  { id: 2, name: "Groceries", kind: "Expense", group: "Essentials", color: "#257de0", archived: false },
  { id: 3, name: "Utilities", kind: "Expense", group: "Essentials", color: "#00b894", archived: false },
  { id: 4, name: "Transport", kind: "Expense", group: "Essentials", color: "#f2a600", archived: false },
  { id: 5, name: "Dining", kind: "Expense", group: "Lifestyle", color: "#f47230", archived: false },
  { id: 6, name: "Shopping", kind: "Expense", group: "Lifestyle", color: "#ee7fac", archived: false },
  { id: 7, name: "Entertainment", kind: "Expense", group: "Lifestyle", color: "#ec4647", archived: false },
  { id: 8, name: "Health", kind: "Expense", group: "Lifestyle", color: "#008a17", archived: false },
  { id: 9, name: "Paycheck", kind: "Income", group: "Income", color: "#008a17", archived: false },
  { id: 10, name: "Transfers", kind: "Transfer", group: "Transfers", color: "#8a8a8a", archived: false },
];

const assignedBase: Record<number, number> = {
  1: 240000,
  2: 105000,
  3: 28000,
  4: 25000,
  5: 45000,
  6: 35000,
  7: 12000,
  8: 15000,
};

type Merchant = {
  merchant: string;
  description: string;
  providerCategory: string;
  category: CategoryId;
  perMonth: number;
  min: number;
  max: number;
};

const merchants: Merchant[] = [
  { merchant: "Whole Foods", description: "WHOLEFDS MKT #10234", providerCategory: "groceries", category: 2, perMonth: 5, min: 4500, max: 16000 },
  { merchant: "Trader Joe's", description: "TRADER JOE S #552", providerCategory: "groceries", category: 2, perMonth: 4, min: 3000, max: 9500 },
  { merchant: "Costco", description: "COSTCO WHSE #0481", providerCategory: "groceries", category: 2, perMonth: 1, min: 12000, max: 26000 },
  { merchant: "PG&E", description: "PG&E WEB ONLINE PMT", providerCategory: "utilities", category: 3, perMonth: 1, min: 11000, max: 17000 },
  { merchant: "Comcast", description: "COMCAST XFINITY 800-266", providerCategory: "utilities", category: 3, perMonth: 1, min: 8900, max: 8900 },
  { merchant: "Uber", description: "UBER *TRIP HELP.UBER.COM", providerCategory: "transportation", category: 4, perMonth: 4, min: 1400, max: 4200 },
  { merchant: "Shell", description: "SHELL OIL 57444", providerCategory: "fuel", category: 4, perMonth: 2, min: 4200, max: 6800 },
  { merchant: "Tartine", description: "TARTINE BAKERY SF", providerCategory: "dining", category: 5, perMonth: 3, min: 1800, max: 4800 },
  { merchant: "Nopa", description: "NOPA RESTAURANT", providerCategory: "dining", category: 5, perMonth: 2, min: 7000, max: 16000 },
  { merchant: "Starbucks", description: "STARBUCKS STORE 09912", providerCategory: "dining", category: 5, perMonth: 5, min: 550, max: 1400 },
  { merchant: "Amazon", description: "AMZN Mktp US*2K41", providerCategory: "shopping", category: 6, perMonth: 4, min: 1500, max: 9000 },
  { merchant: "Target", description: "TARGET 00012345", providerCategory: "shopping", category: 6, perMonth: 1, min: 3000, max: 12000 },
  { merchant: "Netflix", description: "NETFLIX.COM", providerCategory: "entertainment", category: 7, perMonth: 1, min: 2299, max: 2299 },
  { merchant: "Spotify", description: "SPOTIFY USA", providerCategory: "entertainment", category: 7, perMonth: 1, min: 1699, max: 1699 },
  { merchant: "AMC Theatres", description: "AMC 1000 VAN NESS", providerCategory: "entertainment", category: 7, perMonth: 1, min: 3200, max: 5400 },
  { merchant: "CVS", description: "CVS/PHARMACY #09871", providerCategory: "health", category: 8, perMonth: 1, min: 1200, max: 6500 },
];

export const rules: Rule[] = [
  { id: 1, priority: 1, matcher: { MerchantEquals: "Whole Foods" }, amount_min: null, amount_max: null, account: null, category: 2 },
  { id: 2, priority: 2, matcher: { MerchantContains: "Uber" }, amount_min: null, amount_max: null, account: null, category: 4 },
  { id: 3, priority: 3, matcher: { DescriptionContains: "PG&E" }, amount_min: null, amount_max: null, account: null, category: 3 },
  { id: 4, priority: 4, matcher: { MerchantEquals: "Netflix" }, amount_min: null, amount_max: null, account: null, category: 7 },
];

function random(seed: number): () => number {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function isoDate(month: Month, day: number): string {
  return `${month}-${String(day).padStart(2, "0")}`;
}

export function assignmentKey(category: CategoryId, month: Month): string {
  return `${category}:${month}`;
}

export function createFixtures(today: Date = new Date()): Fixtures {
  const rand = random(42);
  const thisMonth = monthOf(today);
  const todayDay = today.getDate();
  const transactions: Transaction[] = [];
  let nextId = 1;

  const push = (tx: Omit<Transaction, "id" | "provider_id" | "status">) => {
    const id = nextId++;
    const recent = tx.date >= isoDate(thisMonth, Math.max(1, todayDay - 1));
    transactions.push({
      ...tx,
      id,
      provider_id: `txn_${id.toString(36).padStart(6, "0")}`,
      status: recent && tx.amount < 0 ? "Pending" : "Posted",
    });
  };

  const accountFor = (category: CategoryId) => {
    if (category === 1 || category === 3) return 1;
    return rand() < 0.55 ? 2 : 4;
  };

  const categorizationFor = (merchant: string, category: CategoryId): Categorization => {
    const rule = rules.find(
      (r) => r.category === category && "MerchantEquals" in r.matcher && r.matcher.MerchantEquals === merchant,
    );
    if (rule) return { Rule: { rule: rule.id } };
    if (merchant === "Uber") return { Rule: { rule: 2 } };
    if (merchant === "PG&E") return { Rule: { rule: 3 } };
    if (rand() < 0.2) return { Manual: { by: 1 } };
    return { Model: { confidence: Math.round((0.72 + rand() * 0.26) * 100) / 100 } };
  };

  for (let offset = -6; offset <= 0; offset++) {
    const month = addMonths(thisMonth, offset);
    const lastDay = offset === 0 ? todayDay : daysInMonth(month);

    const fixed = (day: number, tx: Omit<Transaction, "id" | "provider_id" | "status" | "date">) => {
      if (day <= lastDay) push({ ...tx, date: isoDate(month, day) });
    };

    fixed(1, {
      account: 1, amount: -240000, merchant: "Mission Property Mgmt", description: "ACH DEBIT MISSION PROP MGMT RENT",
      provider_category: "home", category: 1, categorization: { Manual: { by: 1 } },
    });
    for (const day of [1, 15]) {
      fixed(day, {
        account: 1, amount: 420000, merchant: "Acme Corp", description: "ACME CORP PAYROLL DIRECT DEP",
        provider_category: "income", category: 9, categorization: { Model: { confidence: 0.97 } },
      });
    }
    for (const day of [5, 20]) {
      fixed(day, {
        account: 3, amount: 310000, merchant: "Northwind Health", description: "NORTHWIND HEALTH PAYROLL",
        provider_category: "income", category: 9, categorization: { Model: { confidence: 0.95 } },
      });
    }
    fixed(25, {
      account: 1, amount: -150000, merchant: "Transfer to Ally", description: "ONLINE TRANSFER TO ALLY SAV",
      provider_category: "transfer", category: 10, categorization: { Manual: { by: 1 } },
    });

    for (const m of merchants) {
      const count = Math.max(0, Math.round(m.perMonth + (rand() - 0.5) * 2));
      for (let i = 0; i < count; i++) {
        const day = 1 + Math.floor(rand() * daysInMonth(month));
        if (day > lastDay) continue;
        const cents = Math.round((m.min + rand() * (m.max - m.min)) / 10) * 10;
        push({
          account: accountFor(m.category),
          date: isoDate(month, day),
          amount: -cents,
          merchant: m.merchant,
          description: m.description,
          provider_category: m.providerCategory,
          category: m.category,
          categorization: categorizationFor(m.merchant, m.category),
        });
      }
    }
  }

  const review: { merchant: string; description: string; provider_category: string | null; amount: number }[] = [
    { merchant: "Trader Joe's", description: "TRADER JOE S #119", provider_category: "groceries", amount: -6342 },
    { merchant: "Blue Bottle Coffee", description: "BLUE BOTTLE COFFEE HAYES", provider_category: "dining", amount: -1275 },
    { merchant: "Venmo", description: "VENMO PAYMENT 1029384", provider_category: null, amount: -4500 },
    { merchant: "REI", description: "REI #127 SAN FRANCISCO", provider_category: "shopping", amount: -12899 },
  ];
  review.forEach((r, i) => {
    push({
      account: i % 2 === 0 ? 2 : 4,
      date: isoDate(thisMonth, Math.max(1, todayDay - i)),
      amount: r.amount,
      merchant: r.merchant,
      description: r.description,
      provider_category: r.provider_category,
      category: null,
      categorization: "Uncategorized",
    });
  });

  transactions.sort((a, b) => (a.date === b.date ? b.id - a.id : a.date < b.date ? 1 : -1));

  const assignments = new Map<string, number>();
  for (let offset = -6; offset <= 0; offset++) {
    const month = addMonths(thisMonth, offset);
    for (const [category, amount] of Object.entries(assignedBase)) {
      if (offset === 0 && category === "8") continue;
      assignments.set(assignmentKey(Number(category), month), amount);
    }
  }

  const synced = new Date(today.getTime() - 42 * 60 * 1000).toISOString();
  return {
    users: users.map((u) => ({ ...u })),
    passwords: new Map(users.map((u) => [u.email, MOCK_PASSWORD])),
    enrollments: [
      { id: 1, institution: "Chase", owner: 1, status: "Active", last_synced_at: synced },
      { id: 2, institution: "Ally Bank", owner: 2, status: "Active", last_synced_at: synced },
      { id: 3, institution: "Capital One", owner: 2, status: "Disconnected", last_synced_at: "2026-11-02T08:14:00Z" },
    ],
    accounts: [
      { id: 1, name: "Chase Total Checking", type: "Depository", last4: "4421", owner: 1, balance: 1284350 },
      { id: 2, name: "Chase Sapphire Preferred", type: "Credit", last4: "9013", owner: 1, balance: -184233 },
      { id: 3, name: "Ally Online Savings", type: "Depository", last4: "7730", owner: 2, balance: 3120000 },
      { id: 4, name: "Capital One Quicksilver", type: "Credit", last4: "5512", owner: 2, balance: -61290 },
    ],
    categories: categories.map((c) => ({ ...c })),
    rules: rules.map((r) => ({ ...r })),
    transactions,
    assignments,
  };
}
