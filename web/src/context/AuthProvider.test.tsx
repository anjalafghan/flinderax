import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, test } from "bun:test";
import { AuthProvider } from "./AuthProvider";
import { useAuth } from "./AuthContext";
import { makeEarly } from "@/joy/jar/early";

function Probe() {
  const auth = useAuth();
  return (
    <>
      <output>{auth.token ?? "signed-out"}</output>
      <button type="button" onClick={auth.logout}>
        Sign out
      </button>
    </>
  );
}

afterEach(() => {
  cleanup();
  localStorage.clear();
});

describe("cross-tab authentication", () => {
  test("a session change clears cached account data and updates auth state", () => {
    localStorage.setItem("token", "s_account_a");
    const client = new QueryClient();
    client.setQueryData(["account", "private"], { balance: 10 });
    render(
      <QueryClientProvider client={client}>
        <AuthProvider><Probe /></AuthProvider>
      </QueryClientProvider>,
    );
    expect(screen.getByText("s_account_a")).toBeTruthy();

    localStorage.setItem("token", "s_account_b");
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: "token", newValue: "s_account_b" }));
    });
    expect(screen.getByText("s_account_b")).toBeTruthy();
    expect(client.getQueryData(["account", "private"])).toBeUndefined();
  });

  // Re-review n1: the jar's early answer (it can hold sealed surprises) never outlives its login.
  for (const how of ["sign out", "another tab"] as const) {
    test(`the jar's early answer is dropped on ${how}`, async () => {
      localStorage.setItem("token", "s_account_a");
      let calls = 0;
      const take = makeEarly(() => Promise.resolve(++calls), true, () => 0, () => "same");
      render(
        <QueryClientProvider client={new QueryClient()}>
          <AuthProvider><Probe /></AuthProvider>
        </QueryClientProvider>,
      );
      act(() => {
        if (how === "sign out") screen.getByRole("button", { name: "Sign out" }).click();
        else window.dispatchEvent(new StorageEvent("storage", { key: "token", newValue: "s_account_b" }));
      });
      expect(await take()).toBe(2);
    });
  }
});
