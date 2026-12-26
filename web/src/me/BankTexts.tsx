import { useState } from "react";

import { Panel, SectionHead, pillClass } from "@/components/ui/panel";
import { useKeyStatus, useRotateKey } from "./api";
import { ago } from "./format";
import { ShownOnce } from "./ShownOnce";

/**
 * Bank texts: when the iPhone shortcut last sent one, and a new key for it. Only the key's hash is
 * kept, so a new key is shown once; making one stops the old key at once, so it asks first.
 */
export function BankTexts() {
  const status = useKeyStatus();
  const rotate = useRotateKey();
  const [asking, setAsking] = useState(false);
  const [key, setKey] = useState<string | null>(null);
  const last = status.data?.last_used_at;
  const make = () => {
    setAsking(false);
    rotate.submit((k) => setKey(k.key));
  };
  return (
    <section aria-labelledby="bank-texts-h" className="flex flex-col gap-3">
      <SectionHead className="sr-only" id="bank-texts-h" title="Bank texts" />
      <Panel as="div" className="flex flex-col gap-3">
        {status.data && <p className="m-0 text-body-md text-foreground">{last ? `Last text ${ago(last, status.dataUpdatedAt)}` : "No text yet"}</p>}
        {key ? (
          <ShownOnce what="key" value={key} onDone={() => setKey(null)} />
        ) : asking ? (
          <div className="surface-enter flex flex-col gap-2">
            <p className="m-0 text-body-sm text-foreground">The iPhone shortcut stops working until you paste the new key into it.</p>
            <div className="flex flex-wrap gap-2">
              <button type="button" className={pillClass} disabled={rotate.isPending} onClick={make}>
                Yes, make a new key
              </button>
              <button type="button" className={pillClass} onClick={() => setAsking(false)}>
                Keep the old key
              </button>
            </div>
          </div>
        ) : (
          <div>
            <button
              type="button"
              className={pillClass}
              disabled={rotate.isPending}
              // With no key yet nothing stops working, so there is nothing to ask.
              onClick={() => (status.data?.has_key === false ? make() : setAsking(true))}
            >
              Make a new key
            </button>
          </div>
        )}
        {rotate.error && (
          <p role="alert" className="m-0 text-body-sm text-accent-red">
            {rotate.error.message}
          </p>
        )}
      </Panel>
    </section>
  );
}
