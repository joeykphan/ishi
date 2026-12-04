import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { FAKE_TOKEN, recordRequests, renderApp } from "../test/render";

describe("accounts", () => {
  it("fake Teller connect posts the token and the new bank appears", async () => {
    const posts = recordRequests("post", "/api/enrollments");
    const { user } = renderApp("/accounts");

    const mine = await screen.findByRole("list", { name: "Your banks" });
    expect(within(mine).queryByText("Fake Bank")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Link account" }));

    await waitFor(() => {
      expect(posts).toHaveLength(1);
    });
    expect(posts[0]?.body).toEqual({
      access_token: FAKE_TOKEN,
      enrollment_id: `enr_fake_${FAKE_TOKEN}`,
      institution: "Fake Bank",
    });
    expect(await within(mine).findByText("Fake Bank")).toBeInTheDocument();
  });
});
