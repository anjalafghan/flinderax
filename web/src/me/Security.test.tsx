import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter } from "react-router-dom";

import { AuthContext } from "@/context/AuthContext";
import { Security } from "./Security";

const realFetch = globalThis.fetch;
afterEach(() => {
  cleanup();
  globalThis.fetch = realFetch;
});

function setup(answers: Record<string, { status: number; body: unknown }>) {
  const calls: { path: string; body: unknown }[] = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const path = new URL(String(input instanceof Request ? input.url : input), "http://x").pathname;
    calls.push({ path, body: init?.body ? JSON.parse(String(init.body)) : undefined });
    const a = answers[path] ?? { status: 200, body: {} };
    return new Response(JSON.stringify(a.body), { status: a.status });
  }) as unknown as typeof fetch;
  const auth = { logins: 0, logouts: 0 };
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } })}>
      <MemoryRouter>
        <AuthContext.Provider value={{ isAuthenticated: true, token: "s_x", login: () => void auth.logins++, logout: () => void auth.logouts++, isLoading: false }}>
          <Security />
        </AuthContext.Provider>
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return { calls, auth };
}

describe("Security", () => {
  test("the button waits for both fields, then changes the password and keeps this device signed in", async () => {
    const { calls, auth } = setup({ "/api/common/password": { status: 200, body: { access_token: "t", expires_at: 1, cookie: true } } });
    const button = screen.getByRole("button", { name: "Change password" }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Current password"), { target: { value: "old password" } });
    fireEvent.change(screen.getByLabelText("New password"), { target: { value: "a brand new one" } });
    fireEvent.click(button);
    await waitFor(() => expect(auth.logins).toBe(1));
    expect(calls[0]).toEqual({ path: "/api/common/password", body: { current_password: "old password", new_password: "a brand new one" } });
    expect(auth.logouts).toBe(0);
    expect(await screen.findByRole("status")).toBeTruthy();
  });

  test("a wrong current password shows the server's words", async () => {
    setup({ "/api/common/password": { status: 401, body: { message: "Invalid username or password" } } });
    fireEvent.change(screen.getByLabelText("Current password"), { target: { value: "nope nope" } });
    fireEvent.change(screen.getByLabelText("New password"), { target: { value: "a brand new one" } });
    fireEvent.click(screen.getByRole("button", { name: "Change password" }));
    expect((await screen.findByRole("alert")).textContent).toContain("Invalid username or password");
  });

  test("says both actions also turn off connector tokens", () => {
    setup({});
    expect(screen.getAllByText(/connector tokens/i).length).toBe(2);
  });

  test("sign out on every device asks first, then signs out here too", async () => {
    const { calls, auth } = setup({});
    fireEvent.click(screen.getByRole("button", { name: "Sign out on every device" }));
    expect(calls.length).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("button", { name: "Sign out on every device" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Sign out on every device" }));
    fireEvent.click(screen.getByRole("button", { name: "Yes, sign out everywhere" }));
    await waitFor(() => expect(auth.logouts).toBe(1));
    expect(calls[0]!.path).toBe("/api/common/sign-out-everywhere");
  });
});
