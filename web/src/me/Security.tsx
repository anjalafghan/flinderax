import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import { useNavigate } from "react-router-dom";

import { Input } from "@/components/ui/input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { useAuth } from "@/context/AuthContext";
import api from "@/services/api";
import { loginToKeep } from "@/session";

type Session = { access_token: string; expires_at: number; cookie?: boolean };

const errorText = (e: unknown) => (e instanceof Error && e.message ? e.message : "That didn't work. Try again.");

/**
 * Changing the password (this device stays signed in on a fresh session; every other device is
 * signed out) and "Sign out on every device" with a confirm step.
 */
export function Security() {
  const { login, logout } = useAuth();
  const navigate = useNavigate();
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [done, setDone] = useState(false);
  const [confirming, setConfirming] = useState(false);

  const change = useMutation({
    mutationFn: () => api.post<Session>("/api/common/password", { current_password: current, new_password: next }).then((r) => r.data),
    onSuccess: (data) => {
      const kept = loginToKeep(data);
      login(kept.token, kept.expiresAt);
      setCurrent("");
      setNext("");
      setDone(true);
    },
  });
  const everywhere = useMutation({
    mutationFn: () => api.post("/api/common/sign-out-everywhere", {}),
    onSuccess: () => {
      logout();
      navigate("/auth");
    },
  });

  return (
    <section aria-labelledby="security-h" className="flex flex-col gap-3">
      <SectionHead className="sr-only" id="security-h" title="Password and sessions" />
      <Panel as="div" className="flex flex-col gap-4">
        <form
          aria-label="Change password"
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            setDone(false);
            change.mutate();
          }}
        >
          <p className="m-0 text-body-sm text-muted-foreground">Changing it signs you out on every other device and turns off your connector tokens.</p>
          <label className="flex max-w-xs flex-col gap-1 text-label-sm text-muted-foreground">
            Current password
            <Input type="password" value={current} maxLength={128} autoComplete="current-password" onChange={(e) => setCurrent(e.target.value)} />
          </label>
          <label className="flex max-w-xs flex-col gap-1 text-label-sm text-muted-foreground">
            New password
            <Input type="password" value={next} maxLength={128} autoComplete="new-password" onChange={(e) => setNext(e.target.value)} />
          </label>
          <p className="m-0 text-body-sm text-muted-foreground">8 to 128 characters.</p>
          <div>
            <button type="submit" className={pillClass} disabled={change.isPending || !current || next.length < 8}>
              Change password
            </button>
          </div>
          {change.error && (
            <p role="alert" className="m-0 text-body-sm text-accent-red">
              {errorText(change.error)}
            </p>
          )}
          {done && (
            <p role="status" className="m-0 text-body-sm text-foreground">
              Password changed. Other devices are signed out.
            </p>
          )}
        </form>
        <div className="flex flex-col gap-3 border-t border-separator pt-4">
          <p className="m-0 text-body-sm text-muted-foreground">Lost a phone, or used a shared one? This ends every session, this one too, stops notifications on every device, and turns off your connector tokens.</p>
          {confirming ? (
            <div className="flex flex-wrap gap-2">
              <button type="button" className={pillClass} disabled={everywhere.isPending} onClick={() => everywhere.mutate()}>
                Yes, sign out everywhere
              </button>
              <button type="button" className={pillClass} onClick={() => setConfirming(false)}>
                Cancel
              </button>
            </div>
          ) : (
            <div>
              <button type="button" className={pillClass} onClick={() => setConfirming(true)}>
                Sign out on every device
              </button>
            </div>
          )}
          {everywhere.error && (
            <p role="alert" className="m-0 text-body-sm text-accent-red">
              {errorText(everywhere.error)}
            </p>
          )}
        </div>
      </Panel>
    </section>
  );
}
