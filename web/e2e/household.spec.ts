import { expect, test, type Page } from "@playwright/test";
import type { Dashboard, TransactionPage } from "../src/api/generated";
import { FAKE_TELLER_URL } from "../playwright.config";

const alex = { name: "Alex", email: "alex@ishi.test", password: "correct horse" };
const sam = { name: "Sam", email: "sam@ishi.test", password: "battery staple" };
const dollars = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD", maximumFractionDigits: 0 });

function kpi(page: Page, label: string) {
  return page
    .locator("dl > div")
    .filter({ has: page.getByText(label, { exact: true }) })
    .locator("dd")
    .first();
}

async function api<T>(page: Page, path: string): Promise<T> {
  const response = await page.request.get(path);
  expect(response.ok()).toBe(true);
  return (await response.json()) as T;
}

async function syncNow(page: Page, added: RegExp) {
  await page.getByRole("link", { name: "Accounts" }).first().click();
  await page.getByRole("button", { name: "Sync now" }).click();
  await expect(page.getByRole("status")).toHaveText(added);
}

test("a household links a bank, sorts spending, and budgets", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error" && !message.text().includes("401")) errors.push(message.text());
  });

  await test.step("create the household", async () => {
    await page.goto("/");
    await expect(page.getByRole("heading", { name: "Create your household" })).toBeVisible();
    await page.getByLabel("Your name").fill(alex.name);
    await page.getByLabel("Email").fill(alex.email);
    await page.getByLabel("Password").fill(alex.password);
    await page.getByRole("button", { name: "Create household" }).click();
    await expect(page.getByRole("heading", { name: "Accounts" })).toBeVisible();
  });

  await test.step("log out and log back in", async () => {
    await page.getByRole("link", { name: "Settings" }).first().click();
    await page.getByRole("button", { name: "Log out" }).click();
    await expect(page.getByRole("button", { name: "Sign in" })).toBeVisible();
    await page.getByLabel("Email").fill(alex.email);
    await page.getByLabel("Password").fill(alex.password);
    await page.getByRole("button", { name: "Sign in" }).click();
    await expect(page.getByRole("heading", { name: "Overview" })).toBeVisible();
  });

  await test.step("add the spouse in Settings", async () => {
    await page.getByRole("link", { name: "Settings" }).first().click();
    await page.getByLabel("Name").fill(sam.name);
    await page.getByLabel("Email").fill(sam.email);
    await page.getByLabel("Temporary password").fill(sam.password);
    await page.getByRole("button", { name: "Add partner" }).click();
    await expect(page.getByText(sam.email)).toBeVisible();
  });

  await test.step("link a bank with the fake connect", async () => {
    await page.getByRole("link", { name: "Accounts" }).first().click();
    await page.getByRole("button", { name: "Link account" }).click();
    const mine = page.getByRole("list", { name: "Your banks" });
    await expect(mine.getByText("Fake Bank")).toBeVisible();
    await expect(mine.getByText("Not synced yet")).toBeVisible();
  });

  await test.step("sync and see transactions", async () => {
    await syncNow(page, /Sync finished\. \d+ new transactions/);
    await expect(page.getByText("Everyday Checking")).toBeVisible();
    await page.getByRole("link", { name: "Transactions" }).first().click();
    await expect(page.getByRole("list", { name: "Transactions" }).getByText("Safeway").first()).toBeVisible();
  });

  await test.step("the first sync fills in categories from the bank", async () => {
    await page.getByLabel("Search transactions").fill("safeway");
    const list = page.getByRole("list", { name: "Transactions" });
    await expect(list.getByText("From bank category “groceries”").first()).toBeVisible();
    await expect(list.getByText("Needs review", { exact: true })).toHaveCount(0);
  });

  await test.step("categorize with 'always' and see the review count drop", async () => {
    await page.getByRole("link", { name: "Dashboard" }).first().click();
    await expect(kpi(page, "Needs review")).not.toHaveText("0");
    const before = Number(await kpi(page, "Needs review").textContent());
    const venmo = await api<TransactionPage>(page, "/api/transactions?q=venmo&uncategorized=true");
    expect(venmo.items.length).toBeGreaterThan(1);

    await page.getByRole("link", { name: "Transactions" }).first().click();
    await page.getByLabel("Search transactions").fill("venmo");
    await page.getByLabel("Category for Venmo").first().selectOption("Entertainment");
    await page.getByRole("button", { name: "Always categorize Venmo as Entertainment" }).click();
    const list = page.getByRole("list", { name: "Transactions" });
    await expect(list.getByText("Set by hand", { exact: true }).first()).toBeVisible();
    await expect(list.getByText("Needs review", { exact: true })).toHaveCount(0);

    await page.getByRole("link", { name: "Dashboard" }).first().click();
    await expect(kpi(page, "Needs review")).toHaveText(String(before - venmo.items.length));
    await page.getByRole("link", { name: "Categories" }).first().click();
    await expect(page.getByText("“Venmo”")).toBeVisible();
  });

  await test.step("paying the credit card does not count as spending", async () => {
    await page.getByRole("link", { name: "Dashboard" }).first().click();
    const spentBefore = await kpi(page, "Spent").textContent();
    const reviewBefore = await kpi(page, "Needs review").textContent();
    // Teller signs a card payment negative on both the checking account and the card.
    for (const [account, description] of [
      ["acc_alex_checking", "PAYMENT TO CASH REWARDS VISA"],
      ["acc_alex_card", "PAYMENT THANK YOU"],
    ]) {
      const added = await page.request.post(`${FAKE_TELLER_URL}/_admin/transactions`, {
        data: { account_id: account, amount: "-250.00", description, category: "loan" },
      });
      expect(added.status()).toBe(201);
    }

    await syncNow(page, /Sync finished\. 2 new transactions,/);
    await page.getByRole("link", { name: "Transactions" }).first().click();
    await page.getByLabel("Search transactions").fill("payment to cash rewards");
    const row = page
      .getByRole("list", { name: "Transactions" })
      .getByRole("listitem")
      .filter({ hasText: "PAYMENT TO CASH REWARDS VISA" })
      .filter({ hasText: "$250.00" });
    await expect(row.getByTitle("Transfer between your accounts")).toBeVisible();
    await expect(row.getByText("Transfer with Cash Rewards Visa ··9876")).toBeVisible();
    await expect(row.getByLabel("Category for PAYMENT TO CASH REWARDS VISA").locator("option:checked")).toHaveText(
      "Credit Card Payment",
    );

    await page.getByRole("link", { name: "Dashboard" }).first().click();
    await expect(kpi(page, "Spent")).toHaveText(spentBefore ?? "");
    await expect(kpi(page, "Needs review")).toHaveText(reviewBefore ?? "");
  });

  await test.step("set a budget and see left to spend", async () => {
    await page.getByRole("link", { name: "Budget" }).first().click();
    const groceries = page.getByRole("listitem", { name: "Groceries" });
    await groceries.getByLabel("Assigned to Groceries").fill("9000");
    await groceries.getByLabel("Assigned to Groceries").press("Enter");
    await expect(groceries.getByLabel("Assigned to Groceries")).toHaveValue("$9,000.00");

    const { spent } = await api<Dashboard>(page, "/api/dashboard");
    await page.getByRole("link", { name: "Dashboard" }).first().click();
    await expect(kpi(page, "Left to spend")).toHaveText(dollars.format((900_000 - spent) / 100));
    await expect(page.getByRole("progressbar", { name: "Groceries spending" })).toHaveAttribute(
      "aria-valuetext",
      /of \$9,000\.00/,
    );
  });

  await test.step("a new transaction from the same merchant follows the rule", async () => {
    const added = await page.request.post(`${FAKE_TELLER_URL}/_admin/transactions`, {
      data: {
        account_id: "acc_alex_checking",
        amount: "-42.10",
        description: "VENMO *SAM RIVERA",
        counterparty: "Venmo",
        category: "general",
      },
    });
    expect(added.status()).toBe(201);

    await syncNow(page, /Sync finished\. 1 new transaction,/);
    await page.getByRole("link", { name: "Transactions" }).first().click();
    await page.getByLabel("Search transactions").fill("venmo");
    const row = page.getByRole("listitem").filter({ hasText: "$42.10" });
    await expect(row.getByLabel("Category for Venmo").locator("option:checked")).toHaveText("Entertainment");
    await expect(row.getByText("Rule", { exact: true })).toBeVisible();
  });

  expect(errors).toEqual([]);
});
