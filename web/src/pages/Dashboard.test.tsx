import { screen, waitFor, within } from "@testing-library/react";
import { http, HttpResponse } from "msw";
import { describe, expect, it } from "vitest";
import type { Dashboard } from "../api/generated";
import { recordRequests, renderApp } from "../test/render";
import { server } from "../test/server";

const dashboard: Dashboard = {
  month: "2026-12",
  left_to_spend: 123456,
  income: 730000,
  spent: 287650,
  cumulative_daily: [
    { day: 1, this_month: 240000, last_month: 240000 },
    { day: 18, this_month: 287650, last_month: 301000 },
    { day: 31, this_month: null, last_month: 455000 },
  ],
  by_category: [
    { category: 2, spent: 61234, assigned: 90000, available: 28766, pace: { kind: "on_track" } },
    { category: 5, spent: 52000, assigned: 45000, available: -7000, pace: { kind: "over" } },
  ],
  alerts: [{ category: 5, kind: "over", overspent: 7000 }],
  needs_review_count: 7,
  recent: [],
};

describe("dashboard", () => {
  it("shows the KPI row and category progress from the API", async () => {
    server.use(http.get("/api/dashboard", () => HttpResponse.json(dashboard)));
    renderApp("/?month=2026-12");

    const leftToSpend = await screen.findByText("Left to spend");
    expect(leftToSpend.parentElement).toHaveTextContent("$1,235");
    expect(screen.getByText("Spent").parentElement).toHaveTextContent("$2,877");
    expect(screen.getByText("Income").parentElement).toHaveTextContent("$7,300");
    expect(screen.getAllByText("Needs review")[0]?.parentElement).toHaveTextContent("7");

    const groceries = screen.getByRole("progressbar", { name: "Groceries spending" });
    expect(groceries).toHaveAttribute("aria-valuetext", "$612.34 of $900.00, On track");
    const dining = screen.getByRole("progressbar", { name: "Dining spending" });
    expect(dining).toHaveAttribute("aria-valuetext", "$520.00 of $450.00, Over");
    expect(screen.getByText("$70 over")).toBeInTheDocument();
  });

  it("accepting a suggestion sends the category and removes the item from the queue", async () => {
    const patches = recordRequests("patch", "/api/transactions/:id");
    const { user } = renderApp("/?month=2026-12");

    const queue = await screen.findByRole("list", { name: "Needs review" });
    await within(queue).findByText("Trader Joe's");
    await user.click(within(queue).getByRole("button", { name: "Accept Groceries for Trader Joe's" }));

    await waitFor(() => {
      expect(patches).toHaveLength(1);
    });
    expect(patches[0]?.body).toEqual({ category_id: 2, create_rule: false });
    await waitFor(() => {
      expect(within(queue).queryByText("Trader Joe's")).not.toBeInTheDocument();
    });
    expect(within(queue).getByText("Venmo")).toBeInTheDocument();
  });
});
