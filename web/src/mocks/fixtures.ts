import type {
  Account,
  Categorization,
  Category,
  CategoryId,
  Enrollment,
  Me,
  Month,
  Owner,
  Rule,
  Transaction,
} from "../api/generated";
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

export const MOCK_PASSWORD = "ishi";

export const users: Me[] = [
  { id: 1, name: "Alex", email: "alex@ishi.test" },
  { id: 2, name: "Sam", email: "sam@ishi.test" },
];

export const categories: Category[] = [
  { id: 1, name: "Housing", kind: "expense", group: "Essentials", color: "#6a4ce2", archived: false },
  { id: 2, name: "Groceries", kind: "expense", group: "Essentials", color: "#257de0", archived: false },
  { id: 3, name: "Utilities", kind: "expense", group: "Essentials", color: "#00b894", archived: false },
  { id: 4, name: "Transport", kind: "expense", group: "Essentials", color: "#f2a600", archived: false },
  { id: 5, name: "Dining", kind: "expense", group: "Lifestyle", color: "#f47230", archived: false },
  { id: 6, name: "Shopping", kind: "expense", group: "Lifestyle", color: "#ee7fac", archived: false },
  { id: 7, name: "Entertainment", kind: "expense", group: "Lifestyle", color: "#ec4647", archived: false },
  { id: 8, name: "Health", kind: "expense", group: "Lifestyle", color: "#008a17", archived: false },
  { id: 9, name: "Paycheck", kind: "income", group: "Income", color: "#008a17", archived: false },
  { id: 10, name: "Transfers", kind: "transfer", group: "Transfers", color: "#8a8a8a", archived: false },
  { id: 11, name: "Credit Card Payment", kind: "transfer", group: "Transfers", color: "#64748b", archived: false },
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
  {
    merchant: "Whole Foods",
    description: "WHOLEFDS MKT #10234",
    providerCategory: "groceries",
    category: 2,
    perMonth: 5,
    min: 4500,
    max: 16000,
  },
  {
    merchant: "Trader Joe's",
    description: "TRADER JOE S #552",
    providerCategory: "groceries",
    category: 2,
    perMonth: 4,
    min: 3000,
    max: 9500,
  },
  {
    merchant: "Costco",
    description: "COSTCO WHSE #0481",
    providerCategory: "groceries",
    category: 2,
    perMonth: 1,
    min: 12000,
    max: 26000,
  },
  {
    merchant: "PG&E",
    description: "PG&E WEB ONLINE PMT",
    providerCategory: "utilities",
    category: 3,
    perMonth: 1,
    min: 11000,
    max: 17000,
  },
  {
    merchant: "Comcast",
    description: "COMCAST XFINITY 800-266",
    providerCategory: "utilities",
    category: 3,
    perMonth: 1,
    min: 8900,
    max: 8900,
  },
  {
    merchant: "Uber",
    description: "UBER *TRIP HELP.UBER.COM",
    providerCategory: "transportation",
    category: 4,
    perMonth: 4,
    min: 1400,
    max: 4200,
  },
  {
    merchant: "Shell",
    description: "SHELL OIL 57444",
    providerCategory: "fuel",
    category: 4,
    perMonth: 2,
    min: 4200,
    max: 6800,
  },
  {
    merchant: "Tartine",
    description: "TARTINE BAKERY SF",
    providerCategory: "dining",
    category: 5,
    perMonth: 3,
    min: 1800,
    max: 4800,
  },
  {
    merchant: "Nopa",
    description: "NOPA RESTAURANT",
    providerCategory: "dining",
    category: 5,
    perMonth: 2,
    min: 7000,
    max: 16000,
  },
  {
    merchant: "Starbucks",
    description: "STARBUCKS STORE 09912",
    providerCategory: "dining",
    category: 5,
    perMonth: 5,
    min: 550,
    max: 1400,
  },
  {
    merchant: "Amazon",
    description: "AMZN Mktp US*2K41",
    providerCategory: "shopping",
    category: 6,
    perMonth: 4,
    min: 1500,
    max: 9000,
  },
  {
    merchant: "Target",
    description: "TARGET 00012345",
    providerCategory: "shopping",
    category: 6,
    perMonth: 1,
    min: 3000,
    max: 12000,
  },
  {
    merchant: "Netflix",
    description: "NETFLIX.COM",
    providerCategory: "entertainment",
    category: 7,
    perMonth: 1,
    min: 2299,
    max: 2299,
  },
  {
    merchant: "Spotify",
    description: "SPOTIFY USA",
    providerCategory: "entertainment",
    category: 7,
    perMonth: 1,
    min: 1699,
    max: 1699,
  },
  {
    merchant: "AMC Theatres",
    description: "AMC 1000 VAN NESS",
    providerCategory: "entertainment",
    category: 7,
    perMonth: 1,
    min: 3200,
    max: 5400,
  },
  {
    merchant: "CVS",
    description: "CVS/PHARMACY #09871",
    providerCategory: "health",
    category: 8,
    perMonth: 1,
    min: 1200,
    max: 6500,
  },
];

export const rules: Rule[] = [
  {
    id: 1,
    priority: 1,
    matcher: { type: "merchant_equals", value: "Whole Foods" },
    amount_min: null,
    amount_max: null,
    account: null,
    category: 2,
  },
  {
    id: 2,
    priority: 2,
    matcher: { type: "merchant_contains", value: "Uber" },
    amount_min: null,
    amount_max: null,
    account: null,
    category: 4,
  },
  {
    id: 3,
    priority: 3,
    matcher: { type: "description_contains", value: "PG&E" },
    amount_min: null,
    amount_max: null,
    account: null,
    category: 3,
  },
  {
    id: 4,
    priority: 4,
    matcher: { type: "merchant_equals", value: "Netflix" },
    amount_min: null,
    amount_max: null,
    account: null,
    category: 7,
  },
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

  type Draft = Omit<Transaction, "id" | "status" | "category" | "suggested_category" | "transfer_account">;
  const push = (tx: Draft, suggested: CategoryId | null = null): Transaction => {
    const recent = tx.date >= isoDate(thisMonth, Math.max(1, todayDay - 1));
    const { categorization } = tx;
    const created: Transaction = {
      ...tx,
      id: nextId++,
      status: recent && tx.amount < 0 ? "pending" : "posted",
      category: categorization.kind === "uncategorized" ? null : categorization.category,
      suggested_category: categorization.kind === "uncategorized" ? suggested : null,
      transfer_account: null,
    };
    transactions.push(created);
    return created;
  };

  // Both halves of a transfer between household accounts, linked to each other as the server links them.
  type Half = Pick<Transaction, "account" | "date" | "merchant" | "description">;
  const pushTransfer = (from: Half, to: Half, amount: number, category: CategoryId) => {
    const out = push({
      ...from,
      amount: -amount,
      provider_category: "loan",
      categorization: { kind: "uncategorized" },
    });
    const into = push({ ...to, amount, provider_category: "loan", categorization: { kind: "uncategorized" } });
    for (const [tx, other] of [
      [out, into],
      [into, out],
    ] as const) {
      tx.category = category;
      tx.categorization = { kind: "transfer", category, counterpart: other.id };
      tx.transfer_account = other.account;
    }
  };

  const accountFor = (category: CategoryId) => {
    if (category === 1 || category === 3) return 1;
    return rand() < 0.55 ? 2 : 4;
  };

  const categorizationFor = (merchant: string, category: CategoryId): Categorization => {
    const rule = rules.find(
      (r) => r.category === category && r.matcher.type === "merchant_equals" && r.matcher.value === merchant,
    );
    if (rule) return { kind: "rule", category, rule: rule.id };
    if (merchant === "Uber") return { kind: "rule", category, rule: 2 };
    if (merchant === "PG&E") return { kind: "rule", category, rule: 3 };
    if (merchant === "CVS" || merchant === "AMC Theatres" || merchant === "Target")
      return { kind: "provider", category };
    if (rand() < 0.2) return { kind: "manual", category, by: 1 };
    return { kind: "model", category, confidence: Math.round((0.72 + rand() * 0.26) * 100) / 100 };
  };

  for (let offset = -6; offset <= 0; offset++) {
    const month = addMonths(thisMonth, offset);
    const lastDay = offset === 0 ? todayDay : daysInMonth(month);

    const fixed = (day: number, tx: Omit<Draft, "date">) => {
      if (day <= lastDay) push({ ...tx, date: isoDate(month, day) });
    };

    fixed(1, {
      account: 1,
      amount: -240000,
      merchant: "Mission Property Mgmt",
      description: "ACH DEBIT MISSION PROP MGMT RENT",
      provider_category: "home",
      categorization: { kind: "manual", category: 1, by: 1 },
    });
    for (const day of [1, 15]) {
      fixed(day, {
        account: 1,
        amount: 420000,
        merchant: "Acme Corp",
        description: "ACME CORP PAYROLL DIRECT DEP",
        provider_category: "income",
        categorization: { kind: "model", category: 9, confidence: 0.97 },
      });
    }
    for (const day of [5, 20]) {
      fixed(day, {
        account: 3,
        amount: 310000,
        merchant: "Northwind Health",
        description: "NORTHWIND HEALTH PAYROLL",
        provider_category: "income",
        categorization: { kind: "model", category: 9, confidence: 0.95 },
      });
    }
    if (lastDay >= 26) {
      pushTransfer(
        {
          account: 1,
          date: isoDate(month, 25),
          merchant: "Transfer to Ally",
          description: "ONLINE TRANSFER TO ALLY SAV",
        },
        {
          account: 3,
          date: isoDate(month, 26),
          merchant: "Transfer from Chase",
          description: "TRANSFER FROM CHASE XXXX4421",
        },
        150000,
        10,
      );
    }
    if (lastDay >= 18) {
      pushTransfer(
        {
          account: 1,
          date: isoDate(month, 18),
          merchant: "Chase Card Autopay",
          description: "CHASE CREDIT CRD AUTOPAY",
        },
        {
          account: 2,
          date: isoDate(month, 18),
          merchant: "Payment Thank You",
          description: "AUTOMATIC PAYMENT - THANK YOU",
        },
        180000,
        11,
      );
    }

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
          categorization: categorizationFor(m.merchant, m.category),
        });
      }
    }
  }

  const review: {
    merchant: string;
    description: string;
    provider_category: string | null;
    amount: number;
    suggested: CategoryId | null;
  }[] = [
    {
      merchant: "Trader Joe's",
      description: "TRADER JOE S #119",
      provider_category: "groceries",
      amount: -6342,
      suggested: 2,
    },
    {
      merchant: "Blue Bottle Coffee",
      description: "BLUE BOTTLE COFFEE HAYES",
      provider_category: "dining",
      amount: -1275,
      suggested: 5,
    },
    {
      merchant: "Venmo",
      description: "VENMO PAYMENT 1029384",
      provider_category: null,
      amount: -4500,
      suggested: null,
    },
    {
      merchant: "REI",
      description: "REI #127 SAN FRANCISCO",
      provider_category: "shopping",
      amount: -12899,
      suggested: 6,
    },
  ];
  review.forEach((r, i) => {
    push(
      {
        account: i % 2 === 0 ? 2 : 4,
        date: isoDate(thisMonth, Math.max(1, todayDay - i)),
        amount: r.amount,
        merchant: r.merchant,
        description: r.description,
        provider_category: r.provider_category,
        categorization: { kind: "uncategorized" },
      },
      r.suggested,
    );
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

  const alex: Owner = { id: 1, name: "Alex" };
  const sam: Owner = { id: 2, name: "Sam" };
  const synced = new Date(today.getTime() - 42 * 60 * 1000).toISOString();
  return {
    users: users.map((u) => ({ ...u })),
    passwords: new Map(users.map((u) => [u.email, MOCK_PASSWORD])),
    enrollments: [
      { id: 1, institution: "Chase", owner: alex, status: "active", last_synced_at: synced, last_error: null },
      { id: 2, institution: "Ally Bank", owner: sam, status: "active", last_synced_at: synced, last_error: null },
      {
        id: 3,
        institution: "Capital One",
        owner: sam,
        status: "disconnected",
        last_synced_at: "2026-11-02T08:14:00Z",
        last_error: "Teller reports the enrollment is disconnected.",
      },
    ],
    accounts: [
      {
        id: 1,
        name: "Chase Total Checking",
        type: "depository",
        subtype: "checking",
        last4: "4421",
        institution: "Chase",
        owner: alex,
        balance: 1284350,
      },
      {
        id: 2,
        name: "Chase Sapphire Preferred",
        type: "credit",
        subtype: "credit_card",
        last4: "9013",
        institution: "Chase",
        owner: alex,
        balance: -184233,
      },
      {
        id: 3,
        name: "Ally Online Savings",
        type: "depository",
        subtype: "savings",
        last4: "7730",
        institution: "Ally Bank",
        owner: sam,
        balance: 3120000,
      },
      {
        id: 4,
        name: "Capital One Quicksilver",
        type: "credit",
        subtype: "credit_card",
        last4: "5512",
        institution: "Capital One",
        owner: sam,
        balance: -61290,
      },
    ],
    categories: categories.map((c) => ({ ...c })),
    rules: rules.map((r) => ({ ...r })),
    transactions,
    assignments,
  };
}
