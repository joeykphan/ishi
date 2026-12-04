import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { recordRequests, renderApp } from "../test/render";

describe("transactions", () => {
  it("recategorizing with 'always' asks the server to create a rule", async () => {
    const patches = recordRequests("patch", "/api/transactions/:id");
    const { user } = renderApp("/transactions?month=2026-12&q=venmo");

    const select = await screen.findByRole("combobox", { name: "Category for Venmo" });
    await user.selectOptions(select, "Shopping");
    await user.click(screen.getByRole("button", { name: "Always categorize Venmo as Shopping" }));

    await waitFor(() => {
      expect(patches).toHaveLength(1);
    });
    expect(patches[0]?.body).toEqual({ category_id: 6, create_rule: true });
    await waitFor(() => {
      expect(screen.getByRole("combobox", { name: "Category for Venmo" })).toHaveDisplayValue("Shopping");
    });
  });

  it("marks a card payment as a transfer and names the account on the other side", async () => {
    renderApp("/transactions?month=2026-12&q=autopay");

    const list = await screen.findByRole("list", { name: "Transactions" });
    const row = (await within(list).findByText("Chase Card Autopay")).closest("li");
    if (row === null) throw new Error("no row for the card payment");
    expect(within(row).getByTitle("Transfer between your accounts")).toBeInTheDocument();
    expect(within(row).getByText("Transfer with Chase Sapphire Preferred ··9013")).toBeInTheDocument();
    expect(within(row).getByRole("combobox", { name: "Category for Chase Card Autopay" })).toHaveDisplayValue(
      "Credit Card Payment",
    );
  });

  it("says when a category came from the bank's own label", async () => {
    renderApp("/transactions?month=2026-12&q=target");

    const list = await screen.findByRole("list", { name: "Transactions" });
    const notes = await within(list).findAllByText("From bank category “shopping”");
    expect(notes.length).toBeGreaterThan(0);
  });
});
