import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { msw } from "msw/vite";
import { configDefaults, defineConfig } from "vitest/config";

// The Ishi server's address. The server reads the same variable and defaults to it too.
const apiAddr = process.env.BIND_ADDR ?? "127.0.0.1:8080";

export default defineConfig(({ command }) => ({
  plugins: [react(), tailwindcss(), ...(command === "serve" ? [msw({ mode: "worker-only" })] : [])],
  server: {
    proxy: { "/api": `http://${apiAddr}` },
  },
  test: {
    environment: "jsdom",
    setupFiles: ["src/test/setup.ts"],
    exclude: [...configDefaults.exclude, "e2e/**"],
    css: false,
    coverage: {
      provider: "v8",
      include: ["src/**/*.{ts,tsx}"],
      exclude: ["src/**/*.test.{ts,tsx}", "src/test/**", "src/mocks/**", "src/api/generated/**"],
      reporter: ["text", "text-summary", "cobertura"],
      thresholds: { lines: 60 },
    },
  },
}));
