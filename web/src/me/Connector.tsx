import { AskForm } from "@/components/ui/ask-form";
import { useState } from "react";

import { Input } from "@/components/ui/input";
import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import type { CreatedToken, TokenView } from "@/services/generated";
import { useCreateToken, useRevokeToken, useTokenAudit, useTokens } from "./api";
import { ago } from "./format";
import { ShownOnce } from "./ShownOnce";

/** The token scopes in the order they are offered and sent, with their plain names. */
const SCOPES = [
  ["money:read", "Read money"],
  ["money:write", "Change money"],
  ["dates:read", "Read Dates"],
  ["dates:write", "Change Dates"],
  ["inbox:write", "Dismiss bank texts"],
] as const;
const DEFAULT_SCOPES = ["money:read", "dates:read", "dates:write"];

const scopeName = (s: string) => SCOPES.find(([id]) => id === s)?.[1] ?? s;

/** Live tokens only: a revoked or expired one no longer opens anything. */
const isLive = (t: TokenView, now: number) => !t.revoked_at && (!t.expires_at || Date.parse(t.expires_at) > now);

/**
 * The Claude connector: where it is, scoped tokens for it (made, shown once, revoked) and what
 * tokens have changed lately. Managed with the signed-in session only; a token cannot reach this.
 */
export function Connector() {
  const tokens = useTokens();
  const auditLog = useTokenAudit();
  const create = useCreateToken();
  const [name, setName] = useState("");
  const [scopes, setScopes] = useState<string[]>(DEFAULT_SCOPES);
  const [expires, setExpires] = useState("");
  const [made, setMade] = useState<CreatedToken | null>(null);
  const toggle = (s: string) => setScopes((on) => (on.includes(s) ? on.filter((x) => x !== s) : [...on, s]));
  const make = () => {
    if (!name.trim() || scopes.length === 0) return;
    setMade(null);
    create.submit({ name: name.trim(), scopes: SCOPES.map(([id]) => id).filter((id) => scopes.includes(id)), ...(expires ? { expires_in_days: Number(expires) } : {}) }, (t) => {
      setMade(t);
      setName("");
    });
  };
  // "Now" is when the list was read, so a render never reads the clock.
  const now = tokens.dataUpdatedAt;
  const live = (tokens.data ?? []).filter((t) => isLive(t, now));
  return (
    <section aria-labelledby="connector-h" className="flex flex-col gap-3">
      <SectionHead className="sr-only" id="connector-h" title="Claude connector" />
      <Panel as="div" className="flex flex-col gap-4">
        <div className="flex flex-col gap-1">
          <p className="m-0 text-body-md text-foreground">Connector address: {location.origin}/mcp</p>
          <p className="m-0 text-body-sm text-muted-foreground">
            Add it in Claude with the header <code className="font-code">Authorization: Bearer &lt;your token&gt;</code>.
          </p>
        </div>

        <form
          className="flex flex-col gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            make();
          }}
        >
          <label className="flex max-w-xs flex-col gap-1 text-label-sm text-muted-foreground">
            Name
            <Input value={name} maxLength={80} autoComplete="off" onChange={(e) => setName(e.target.value)} />
          </label>
          <label className="flex max-w-xs flex-col gap-1 text-label-sm text-muted-foreground">
            Expires
            <select value={expires} onChange={(e) => setExpires(e.target.value)} className="min-h-11 rounded-card border border-separator bg-card px-3 text-body-md text-foreground">
              <option value="">Never</option>
              <option value="30">In 30 days</option>
              <option value="90">In 90 days</option>
              <option value="365">In 365 days</option>
            </select>
          </label>
          <fieldset className="m-0 flex flex-wrap gap-x-4 gap-y-2 border-0 p-0">
            <legend className="sr-only">What it may do</legend>
            {SCOPES.map(([id, label]) => (
              <label key={id} className="inline-flex min-h-11 items-center gap-2 text-body-sm text-foreground">
                <input type="checkbox" className="accent-foreground" checked={scopes.includes(id)} onChange={() => toggle(id)} />
                {label}
              </label>
            ))}
          </fieldset>
          <div>
            <button type="submit" className={pillClass} disabled={create.isPending || !name.trim() || scopes.length === 0}>
              Make a token
            </button>
          </div>
        </form>
        {create.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {create.error.message}
          </p>
        )}
        {made && <ShownOnce what="token" value={made.token} onDone={() => setMade(null)} />}

        {live.length > 0 && (
          <ul aria-label="Tokens" className="m-0 flex list-none flex-col divide-y divide-separator p-0">
            {live.map((t) => (
              <TokenRow key={t.id} token={t} now={now} />
            ))}
          </ul>
        )}
      </Panel>

      {(auditLog.data ?? []).length > 0 && (
        <AskForm label="What tokens changed" plus={false}>
          {() => <Audit rows={auditLog.data ?? []} now={auditLog.dataUpdatedAt} />}
        </AskForm>
      )}
    </section>
  );
}

function TokenRow({ token, now }: { token: TokenView; now: number }) {
  const revoke = useRevokeToken();
  const [armed, setArmed] = useState(false);
  const used = token.last_used_at ? `last used ${ago(token.last_used_at, now)}` : "not used yet";
  return (
    <li className="flex flex-wrap items-center justify-between gap-2 py-2">
      <span className="text-body-sm text-foreground">
        {token.name} · {token.scopes.map(scopeName).join(", ")} · {used}
      </span>
      <span className="flex items-center gap-2">
        {revoke.error && (
          <span role="alert" className="text-body-sm text-accent-red">
            {revoke.error.message}
          </span>
        )}
        <button
          type="button"
          aria-label={armed ? `Tap again to revoke ${token.name}` : `Revoke ${token.name}`}
          className={pillClass}
          disabled={revoke.isPending}
          onClick={() => {
            if (!armed) return setArmed(true);
            setArmed(false);
            revoke.submit(token.id);
          }}
          onBlur={() => setArmed(false)}
        >
          {armed ? "Tap again to revoke" : "Revoke"}
        </button>
      </span>
    </li>
  );
}

/** The newest 10 writes made with a token: method, route template, status and when. */
function Audit({ rows, now }: { rows: { id: number; method: string; route: string; status: number; created_at: string }[]; now: number }) {
  if (rows.length === 0) return null;
  return (
    <Panel as="div" className="flex flex-col gap-2">
      <h3 id="token-audit-h" className="m-0 text-label-sm uppercase tracking-wider text-muted-foreground">
        Recent changes by tokens
      </h3>
      <ul aria-labelledby="token-audit-h" className="m-0 flex list-none flex-col gap-1 p-0">
        {rows.slice(0, 10).map((r) => {
          const line = `${r.method} ${r.route} · ${r.status} · ${ago(r.created_at, now)}`;
          return (
            <li key={r.id} aria-label={line} className="font-mono text-body-sm text-muted-foreground">
              {line}
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}
