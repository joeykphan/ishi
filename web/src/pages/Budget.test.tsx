import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { budgetMonth } from "../mocks/db";
import { resetMockState } from "../mocks/handlers";
import { formatMoney } from "../lib/money";
import { recordRequests, renderApp } from "../test/render";
import { TODAY } from "../test/setup";

describe("budget", () => {
  it("editing an assigned amount saves it and updates available", async () => {
    const state = resetMockState({ today: TODAY });
    const before = budgetMonth(state, "2026-12").lines.find((l) => l.category === 2);
    if (!before) throw new Error("fixture has no Groceries line");
    const expectedAvailable = before.available + (123400 - before.assigned);
    const puts = recordRequests("put", "/api/budget/:month/:category");
    const { user } = renderApp("/budget?month=2026-12");

    const row = await screen.findByRole("listitem", { name: "Groceries" });
    expect(within(row).getByText(formatMoney(before.available))).toBeInTheDocument();
    const input = within(row).getByRole("textbox", { name: "Assigned to Groceries" });
    await user.clear(input);
    await user.type(input, "1,234{Enter}");

    await waitFor(() => {
      expect(puts).toHaveLength(1);
    });
    expect(puts[0]).toMatchObject({ path: "/api/budget/2026-12/2", body: { assigned: 123400 } });
    await within(row).findByText(formatMoney(expectedAvailable));
    expect(input).toHaveValue("$1,234.00");
  });
});
