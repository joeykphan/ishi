import { mkdir } from "node:fs/promises";
import { chromium } from "playwright";

const base = process.env.BASE_URL ?? "http://localhost:5173";
const path = process.env.SCREEN_PATH ?? "/";
const name = process.env.SCREEN_NAME ?? "dashboard";
const outDir = process.env.OUT_DIR ? new URL(`file://${process.env.OUT_DIR}/`) : new URL("../screenshots/", import.meta.url);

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
      viewport,
      colorScheme: scheme,
      deviceScaleFactor: 2,
      isMobile: device === "phone",
      hasTouch: device === "phone",
    });
    const page = await context.newPage();
    page.on("pageerror", (error) => errors.push(`${scheme}/${device}: ${error.message}`));
    page.on("console", (msg) => {
      if (msg.type() === "error") errors.push(`${scheme}/${device}: ${msg.text()}`);
    });
    await page.goto(new URL(path, base).href);
    await page.waitForLoadState("networkidle");
    await page.waitForTimeout(800);
    const height = await page.evaluate(() => globalThis.document.documentElement.scrollHeight);
    await page.setViewportSize({ width: viewport.width, height: Math.max(viewport.height, height) });
    await page.waitForTimeout(400);
    const file = new URL(`${name}-${scheme}-${device}.png`, outDir);
    await page.screenshot({ path: file.pathname });
    console.log(file.pathname);
    await context.close();
  }
}
await browser.close();
if (errors.length > 0) {
  console.error(errors.join("\n"));
  process.exitCode = 1;
}
