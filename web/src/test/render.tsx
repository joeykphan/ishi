import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http } from "msw";
import { createMemoryRouter, RouterProvider } from "react-router";
import { routes } from "../App";
import { createBankConnector } from "../teller/connect";
import { BankConnectorContext } from "../teller/context";
import { server } from "./server";

export const FAKE_TOKEN = "test_token_household";

export function renderApp(path: string) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  const connector = createBankConnector({
    ...import.meta.env,
    VITE_TELLER_CONNECT: "fake",
    VITE_FAKE_TELLER_TOKEN: FAKE_TOKEN,
  });
  const user = userEvent.setup();
  const result = render(
    <QueryClientProvider client={queryClient}>
      <BankConnectorContext value={connector}>
        <RouterProvider router={router} />
      </BankConnectorContext>
    </QueryClientProvider>,
  );
  return { ...result, user, router };
}

export type RecordedRequest = { method: string; path: string; body: unknown };

export function recordRequests(method: "post" | "put" | "patch", path: string): RecordedRequest[] {
  const calls: RecordedRequest[] = [];
  server.use(
    http[method](path, async ({ request }) => {
      const text = await request.clone().text();
      calls.push({
        method: request.method,
        path: new URL(request.url).pathname,
        body: text === "" ? undefined : (JSON.parse(text) as unknown),
      });
      return undefined;
    }),
  );
  return calls;
}
