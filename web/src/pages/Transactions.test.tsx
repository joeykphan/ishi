import { screen, waitFor } from "@testing-library/react";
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
});
