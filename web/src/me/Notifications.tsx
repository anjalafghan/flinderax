import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import api from "@/services/api";
import type { PushStatus } from "@/services/generated";

const supported = () => typeof window !== "undefined" && "serviceWorker" in navigator && "PushManager" in window && typeof Notification !== "undefined";

/** The server's base64url key as the bytes `pushManager.subscribe` wants. */
function urlBase64ToBytes(b64url: string): Uint8Array {
  const padded = b64url.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(b64url.length / 4) * 4, "=");
  return Uint8Array.from(atob(padded), (c) => c.charCodeAt(0));
}

/**
 * Notifications on this browser (ported from the old `NotificationsSection`): a morning digest
 * about today, an evening one about tomorrow and how the week ended. Counts only, never names or
 * amounts.
 */
export function Notifications() {
  const qc = useQueryClient();
  const status = useQuery({ queryKey: ["push"], queryFn: () => api.get<PushStatus>("/api/push").then((r) => r.data), retry: 1 });
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState("");
  const s = status.data;
  if (!s) return null;
  const refresh = () => qc.invalidateQueries({ queryKey: ["push"] });

  const turnOn = async () => {
    setBusy(true);
    setNote("");
    try {
      if ((await Notification.requestPermission()) !== "granted") {
        setNote("Notifications are blocked for this site. Allow them in your browser's settings, then try again.");
        return;
      }
      const reg = await navigator.serviceWorker.ready;
      const sub =
        (await reg.pushManager.getSubscription()) ??
        (await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: urlBase64ToBytes(s.public_key!) as BufferSource }));
      const json = sub.toJSON() as { endpoint?: string; keys?: { p256dh?: string; auth?: string } };
      await api.post("/api/push/subscribe", { endpoint: json.endpoint, p256dh: json.keys?.p256dh, auth: json.keys?.auth }, { headers: { "Idempotency-Key": crypto.randomUUID() } });
      await refresh();
    } catch (e) {
      setNote(e instanceof Error ? e.message : "Couldn't turn notifications on.");
    } finally {
      setBusy(false);
    }
  };

  const turnOff = async () => {
    setBusy(true);
    setNote("");
    try {
      const sub = await (await navigator.serviceWorker.ready).pushManager.getSubscription();
      if (sub) {
        await api.post("/api/push/unsubscribe", { endpoint: sub.endpoint }, { headers: { "Idempotency-Key": crypto.randomUUID() } });
        await sub.unsubscribe();
      }
      await refresh();
    } catch (e) {
      setNote(e instanceof Error ? e.message : "Couldn't turn notifications off.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <section aria-labelledby="notify-h" className="flex flex-col gap-3">
      <SectionHead className="sr-only" id="notify-h" title="Notifications" note={s.subscribed ? "On" : undefined} />
      <Panel as="div" className="flex flex-col gap-3">
        <p className="m-0 text-body-sm text-muted-foreground">
          A nudge each morning about today and each evening about tomorrow. It only counts things; it never shows names or amounts.
        </p>
        {!s.public_key ? (
          <p className="m-0 text-body-sm">Notifications are not set up on this server yet.</p>
        ) : !supported() ? (
          <p className="m-0 text-body-sm">This browser can't show notifications. On an iPhone, add joy to your Home Screen first, then open it from there.</p>
        ) : (
          <div>
            <button type="button" className={pillClass} disabled={busy} onClick={() => void (s.subscribed ? turnOff() : turnOn())}>
              {s.subscribed ? "Turn off notifications" : "Turn on notifications"}
            </button>
          </div>
        )}
        {note && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {note}
          </p>
        )}
      </Panel>
    </section>
  );
}
