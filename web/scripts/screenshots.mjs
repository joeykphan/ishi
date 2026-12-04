// Screenshots the running app in light and dark mode at desktop and phone width.
// Seed it first with scripts/seed-demo.mjs.
//
//   BASE_URL=http://127.0.0.1:8080 node scripts/screenshots.mjs

import { mkdir } from "node:fs/promises";
import { chromium } from "playwright";

const base = process.env.BASE_URL ?? "http://127.0.0.1:8080";
const email = process.env.HEARTH_EMAIL ?? "alex@hearth.test";
const password = process.env.HEARTH_PASSWORD ?? "hearth-demo";
const outDir = new URL("../screenshots/", import.meta.url);

const pages = {
  dashboard: { path: "/", ready: (page) => page.getByText("Spending this month") },
  transactions: { path: "/transactions", ready: (page) => page.getByRole("list", { name: "Transactions" }) },
  budget: { path: "/budget", ready: (page) => page.getByRole("listitem", { name: "Groceries" }) },
  accounts: { path: "/accounts", ready: (page) => page.getByRole("list", { name: "Your banks" }) },
};
const viewports = {
  desktop: { width: 1440, height: 1000 },
  phone: { width: 390, height: 844 },
};

await mkdir(outDir, { recursive: true });
const browser = await chromium.launch();
const errors = [];
for (const scheme of ["light", "dark"]) {
  for (const [device, viewport] of Object.entries(viewports)) {
    const context = await browser.newContext({
      baseURL: base,
      viewport,
      colorScheme: scheme,
      deviceScaleFactor: 2,
      isMobile: device === "phone",
      hasTouch: device === "phone",
    });
    const login = await context.request.post("/api/auth/login", { data: { email, password } });
    if (!login.ok()) throw new Error(`login failed: ${login.status()} ${await login.text()}`);
    const page = await context.newPage();
    page.on("pageerror", (error) => errors.push(`${scheme}/${device}: ${error.message}`));
    page.on("console", (msg) => {
      if (msg.type() === "error") errors.push(`${scheme}/${device}: ${msg.text()}`);
    });
    for (const [name, { path, ready }] of Object.entries(pages)) {
      await page.setViewportSize(viewport);
      await page.goto(path);
      await ready(page).first().waitFor();
      await page.waitForLoadState("networkidle");
      await page.waitForTimeout(600);
      const overflow = await page.evaluate(
        () => globalThis.document.documentElement.scrollWidth - globalThis.innerWidth,
      );
      if (overflow > 0) errors.push(`${name} ${scheme}/${device}: page scrolls sideways by ${overflow}px`);
      const file = new URL(`${name}-${scheme}-${device}.png`, outDir);
      // The phone nav is fixed to the viewport, so a full-page capture would paint it mid-page.
      await page.screenshot({ path: file.pathname, fullPage: device === "desktop" });
      console.log(file.pathname);
    }
    await context.close();
  }
}
await browser.close();
if (errors.length > 0) {
  console.error(errors.join("\n"));
  process.exitCode = 1;
}
