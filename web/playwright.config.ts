import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { defineConfig, devices } from "@playwright/test";

// Workers re-evaluate this file, so the temp dir is created once and handed down through the environment.
process.env.HEARTH_E2E_DIR ??= mkdtempSync(join(tmpdir(), "hearth-e2e-"));
const dir = process.env.HEARTH_E2E_DIR;

export const FAKE_TELLER_URL = "http://127.0.0.1:18787";
const SERVER_ADDR = "127.0.0.1:18080";
const dist = join(dir, "dist");

export default defineConfig({
  testDir: "e2e",
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  reporter: "list",
  timeout: 60_000,
  use: {
    baseURL: `http://${SERVER_ADDR}`,
    trace: "retain-on-failure",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: [
    {
      command: "cargo build --release -p fake-teller && ../target/release/fake-teller",
      env: { FAKE_TELLER_PORT: "18787" },
      url: `${FAKE_TELLER_URL}/accounts`,
      timeout: 300_000,
      reuseExistingServer: false,
      stdout: "ignore",
      stderr: "pipe",
    },
    {
      command: `pnpm exec vite build --outDir ${dist} --emptyOutDir && cargo build --release -p hearth-server && ../target/release/hearth-server`,
      env: {
        VITE_TELLER_CONNECT: "fake",
        VITE_FAKE_TELLER_TOKEN: "token_alex",
        BIND_ADDR: SERVER_ADDR,
        DATABASE_PATH: join(dir, "hearth.db"),
        WEB_DIST: dist,
        TELLER_BASE_URL: FAKE_TELLER_URL,
        SYNC_INTERVAL_MINUTES: "0",
      },
      url: `http://${SERVER_ADDR}/`,
      timeout: 300_000,
      reuseExistingServer: false,
      stdout: "ignore",
      stderr: "pipe",
    },
  ],
});
