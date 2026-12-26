import { Link } from "react-router-dom";
import { months, usePlanning } from "./usePlanning";
import { inr } from "../format";

export function ReviewLink() {
  const { data } = usePlanning();
  const r = data?.review;
  return (
    <Link
      to="/money/planning"
      className="flex flex-wrap items-center justify-between gap-2 rounded-card border border-separator bg-card p-4 md:p-6"
    >
      <span className="text-card-title">Financial review ↗</span>
      {data && r && (
        <span className="text-body-sm tabular-nums">
          Emergency cover · {months(r.runway.months)}
          {!Number(data.profile.essentials) && " (provisional)"} · Tax reserve {inr(r.tax_paise)}
        </span>
      )}
      <span className="w-full text-body-sm text-muted-foreground">
        {r?.actions[0]?.text ?? "Check protection, long-term savings and household risks."}
      </span>
    </Link>
  );
}
