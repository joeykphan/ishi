// Seeds a fresh Hearth server, backed by fake-teller, with a two-person household:
// Alex links token_alex, Sam links token_sam, most merchants get an "always" rule,
// and this month's budget takes the suggested amounts. A few merchants stay in review.
//
//   BASE_URL=http://127.0.0.1:8080 node scripts/seed-demo.mjs

const base = process.env.BASE_URL ?? "http://127.0.0.1:8080";

export const people = {
  alex: { name: "Alex", email: "alex@hearth.test", password: "hearth-demo", token: "token_alex", bank: "Maple Credit Union" },
  sam: { name: "Sam", email: "sam@hearth.test", password: "hearth-demo", token: "token_sam", bank: "Harbor Bank" },
};

const rules = {
  "Acme Corp": "Paycheck",
  Globex: "Paycheck",
  "Parkside Apartments": "Rent & Mortgage",
  "PG&E": "Utilities",
  Comcast: "Utilities",
  "PAYMENT TO CASH REWARDS VISA": "Credit Card Payment",
  "PAYMENT THANK YOU": "Credit Card Payment",
  "PAYMENT TO TRAVEL CARD": "Credit Card Payment",
  "PAYMENT RECEIVED": "Credit Card Payment",
  Safeway: "Groceries",
  "Trader Joe's": "Groceries",
  Starbucks: "Dining",
  Shell: "Transportation",
  Uber: "Transportation",
  Netflix: "Subscriptions",
  Spotify: "Subscriptions",
  "Fitness SF": "Fitness",
};

const account = ({ name, email, password }) => ({ name, email, password });
const credentials = ({ email, password }) => ({ email, password });

function session() {
  let cookie = "";
  return async function call(method, path, body) {
    const response = await fetch(`${base}/api${path}`, {
      method,
      headers: { "content-type": "application/json", cookie },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const set = response.headers.get("set-cookie");
    if (set) cookie = set.split(";")[0];
    if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${await response.text()}`);
    return response.status === 204 ? undefined : response.json();
  };
}

const alex = session();
await alex("POST", "/users", account(people.alex));
await alex("POST", "/auth/login", credentials(people.alex));
await alex("POST", "/users", account(people.sam));
await alex("POST", "/enrollments", { access_token: people.alex.token, enrollment_id: "enr_alex", institution: people.alex.bank });

const sam = session();
await sam("POST", "/auth/login", credentials(people.sam));
await sam("POST", "/enrollments", { access_token: people.sam.token, enrollment_id: "enr_sam", institution: people.sam.bank });

const run = await alex("POST", "/sync");
console.log(`sync ${run.outcome}: ${run.added} added`);

const categories = new Map((await alex("GET", "/categories")).map((c) => [c.name, c.id]));
for (const [merchant, name] of Object.entries(rules)) {
  const page = await alex("GET", `/transactions?q=${encodeURIComponent(merchant)}`);
  const tx = page.items.findLast((t) => t.merchant === merchant);
  if (!tx) throw new Error(`no transaction from ${merchant}`);
  await alex("PATCH", `/transactions/${tx.id}`, { category_id: categories.get(name), create_rule: true });
}

const month = new Date().toISOString().slice(0, 7);
const budget = await alex("POST", `/budget/${month}/apply-suggestions`);
const dashboard = await alex("GET", "/dashboard");
console.log(
  `budgeted ${budget.totals.assigned / 100}, spent ${dashboard.spent / 100}, ${dashboard.needs_review_count} need review`,
);
