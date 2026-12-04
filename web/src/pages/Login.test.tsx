import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { resetMockState } from "../mocks/handlers";
import { renderApp } from "../test/render";
import { TODAY } from "../test/setup";

describe("login", () => {
  it("shows the server's message when the password is wrong", async () => {
    resetMockState({ today: TODAY, session: null });
    const { user } = renderApp("/");

    await user.type(await screen.findByLabelText("Email"), "alex@hearth.test");
    await user.type(screen.getByLabelText("Password"), "not-the-password");
    await user.click(screen.getByRole("button", { name: "Sign in" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("That email and password don't match.");
  });

  it("sends a new household to the create form", async () => {
    const state = resetMockState({ today: TODAY, session: null });
    state.users = [];
    renderApp("/");

    expect(await screen.findByRole("heading", { name: "Create your household" })).toBeInTheDocument();
  });
});
