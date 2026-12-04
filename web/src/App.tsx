import { QueryClientProvider, type QueryClient } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";
import { createBrowserRouter, Navigate, RouterProvider, useLocation, type RouteObject } from "react-router";
import { ApiError } from "./api/client";
import { useMe } from "./api/queries";
import { AppShell } from "./components/AppShell";
import { ErrorState } from "./components/ui";
import { AccountsPage } from "./pages/Accounts";
import { BudgetPage } from "./pages/Budget";
import { CategoriesPage } from "./pages/Categories";
import { DashboardPage } from "./pages/Dashboard";
import { LoginPage, SetupPage } from "./pages/Login";
import { SettingsPage } from "./pages/Settings";
import { TransactionsPage } from "./pages/Transactions";

function RequireAuth({ children }: { children: ReactNode }) {
  const me = useMe();
  const location = useLocation();
  if (me.isPending) {
    return (
      <div role="status" aria-label="Loading Hearth" className="grid min-h-dvh place-items-center">
        <span className="size-6 animate-spin rounded-full border-2 border-surface-3 border-t-accent" />
      </div>
    );
  }
  if (me.error instanceof ApiError && me.error.status === 401) {
    return (
      <Navigate
        to={me.error.code === "setup_required" ? "/setup" : "/login"}
        replace
        state={{ from: location.pathname + location.search }}
      />
    );
  }
  if (me.isError) {
    return (
      <div className="grid min-h-dvh place-items-center">
        <ErrorState error={me.error} onRetry={() => void me.refetch()} />
      </div>
    );
  }
  return children;
}

export const routes: RouteObject[] = [
  { path: "/login", element: <LoginPage /> },
  { path: "/setup", element: <SetupPage /> },
  {
    path: "/",
    element: (
      <RequireAuth>
        <AppShell />
      </RequireAuth>
    ),
    children: [
      { index: true, element: <DashboardPage /> },
      { path: "transactions", element: <TransactionsPage /> },
      { path: "budget", element: <BudgetPage /> },
      { path: "categories", element: <CategoriesPage /> },
      { path: "accounts", element: <AccountsPage /> },
      { path: "settings", element: <SettingsPage /> },
      { path: "*", element: <Navigate to="/" replace /> },
    ],
  },
];

export function App({ queryClient }: { queryClient: QueryClient }) {
  const [router] = useState(() => createBrowserRouter(routes));
  return (
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  );
}
