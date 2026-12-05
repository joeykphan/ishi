// Seeds a fresh Ishi server, backed by fake-teller, with a two-person household:
// Alex links token_alex and Sam links token_sam. The first sync categorizes most
// transactions from the bank's labels and pairs card payments and transfers on its
// own. One "always" rule files Netflix under Subscriptions instead of Entertainment,
// and this month's budget takes the suggested amounts. Venmo payments and checks
// stay in review.
//
//   BASE_URL=http://127.0.0.1:8080 node scripts/seed-demo.mjs

const base = process.env.BASE_URL ?? "http://127.0.0.1:8080";

export const people = {
  alex: {
    name: "Alex",
    email: "alex@ishi.test",
    password: "ishi-demo",
    token: "token_alex",
    bank: "Maple Credit Union",
  },
  sam: { name: "Sam", email: "sam@ishi.test", password: "ishi-demo", token: "token_sam", bank: "Harbor Bank" },
};

const rules = {
  Netflix: "Subscriptions",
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
await alex("POST", "/enrollments", {
  access_token: people.alex.token,
  enrollment_id: "enr_alex",
  institution: people.alex.bank,
});

const sam = session();
await sam("POST", "/auth/login", credentials(people.sam));
await sam("POST", "/enrollments", {
  access_token: people.sam.token,
  enrollment_id: "enr_sam",
  institution: people.sam.bank,
});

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
