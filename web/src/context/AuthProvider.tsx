import React, { useCallback, useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { clearSession, isCookieSession } from "../session";
import { AuthContext } from "./AuthContext";
import { storageGet, storageSet } from "@/utils/storage";
import { forgetEarly } from "@/joy/jar/early";
import { forgetSeen } from "@/motion/last-seen";

/** True for an older bearer login whose stored expiry has passed. A cookie login is renewed in its
 *  cookie, so only the server knows when it really ends (a 401). */
function isExpiredBearer(token: string | null): boolean {
  const expiresAt = storageGet("expires_at");
  return (
    !!token &&
    !isCookieSession(token) &&
    !!expiresAt &&
    Date.now() > parseInt(expiresAt) * 1000
  );
}

export const AuthProvider: React.FC<{ children: React.ReactNode }> = ({
  children,
}) => {
  // A token whose expiry has passed is dropped while the state is first made, so the page never shows it as signed in.
  const [token, setToken] = useState<string | null>(() => {
    const storedToken = storageGet("token");
    if (isExpiredBearer(storedToken)) {
      clearSession();
      return null;
    }
    return storedToken;
  });
  // The token is read synchronously above, so there is nothing to wait for.
  const isLoading = false;
  const queryClient = useQueryClient();

  // localStorage is shared across tabs, while React state and query caches are not.
  // Clear account-scoped data whenever another tab changes or ends the session.
  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key !== "token" && event.key !== "expires_at" && event.key !== null) return;
      const nextToken = storageGet("token");
      forgetEarly();
      forgetSeen();
      queryClient.clear();
      setToken(nextToken);
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, [queryClient]);

  const logout = useCallback(() => {
    // Ends the cookie on the server (best effort: a stale cookie is harmless and expires on its own).
    if (isCookieSession(storageGet("token"))) {
      try {
        void fetch("/api/common/logout", {
          method: "POST",
          headers: { "Content-Type": "application/json", "X-Joy": "1" },
          body: "{}",
        }).catch(() => {});
      } catch {
        /* ignore */
      }
    }
    // The token, drafts and saved offline copies all belong to this login: drop them with it.
    clearSession();
    // Cached responses belong to this login too; the next user must not see them (nor the jar's
    // early answer).
    forgetEarly();
      forgetSeen();
    queryClient.clear();
    setToken(null);
  }, [queryClient]);

  useEffect(() => {
    if (isExpiredBearer(token)) {
      // The page is leaving, so clear storage directly: the reload resets the state.
      clearSession();
      window.location.href = "/auth";
    }
  }, [token]);

  const login = (newToken: string, expiresAt: number) => {
    forgetEarly();
      forgetSeen();
    storageSet("token", newToken);
    storageSet("expires_at", expiresAt.toString());
    setToken(newToken);
  };

  return (
    <AuthContext.Provider
      value={{ isAuthenticated: !!token, token, login, logout, isLoading }}
    >
      {children}
    </AuthContext.Provider>
  );
};
