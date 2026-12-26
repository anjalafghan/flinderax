import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import api from "@/services/api";

type Me = { user_id: string; user_name: string; user_role: string };

const useMe = () => useQuery({ queryKey: ["me"], queryFn: () => api.get<Me>("/api/me").then((r) => r.data) });

/** Hands `data` to the browser as a file (an object URL that is dropped straight away). */
function saveJson(name: string, data: unknown) {
  const url = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], { type: "application/json" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

/** Who is signed in, and a copy of everything the person owns, as a JSON file. */
export function Account() {
  const me = useMe();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const download = async () => {
    setBusy(true);
    setError(null);
    try {
      const { data } = await api.get<unknown>("/api/export");
      saveJson(`joy-${new Date().toISOString().slice(0, 10)}.json`, data);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Couldn't download your data.");
    } finally {
      setBusy(false);
    }
  };
  return (
    <section aria-labelledby="account-h" className="flex flex-col gap-3">
      <SectionHead className="sr-only" id="account-h" title="Your account" />
      <Panel as="div" className="flex flex-col gap-3">
        {me.data && <p className="m-0 text-body-md text-foreground">Signed in as {me.data.user_name}</p>}
        <p className="m-0 text-body-sm text-muted-foreground">A file with all your money and people, to keep.</p>
        <div>
          <button type="button" className={pillClass} disabled={busy} onClick={() => void download()}>
            Download my data
          </button>
        </div>
        {error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {error}
          </p>
        )}
      </Panel>
    </section>
  );
}
