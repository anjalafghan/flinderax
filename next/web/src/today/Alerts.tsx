import { Link } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import type { Alert } from "@/services/generated";

/** What wants an answer, one link each to where it is answered. Monochrome: an alert is not data. */
export function Alerts({ alerts }: { alerts: Alert[] }) {
  if (alerts.length === 0) return null;
  return (
    <Panel aria-label="Needs you" className="flex flex-col p-2 md:p-3">
      <ul className="m-0 flex list-none flex-col p-0">
        {alerts.map((a) => (
          <li key={`${a.kind}:${a.to}`} className="border-b border-separator last:border-b-0">
            <Link to={a.to} viewTransition className="flex min-h-11 items-center justify-between gap-3 rounded-card px-2 py-2 text-body-md font-semibold text-foreground no-underline transition-colors duration-180 ease-state hover:bg-raised">
              <span>{a.text}</span>
              <span aria-hidden className="shrink-0 text-muted-foreground">
                →
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </Panel>
  );
}
