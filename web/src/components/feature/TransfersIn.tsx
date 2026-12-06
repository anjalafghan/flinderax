import { ChipGroup } from "@/components/ui/chips";
import { keys, usePlannerMutation, useTransfers } from "@/hooks/usePlanner";
import { movesApi } from "@/services/api";
import type { TransferIn, TransferPurpose } from "@/services/types";
import { formatINR } from "@/utils/money";

const OPTIONS: { value: TransferPurpose; label: string }[] = [
  { value: "savings", label: "Savings" },
  { value: "card", label: "Card" },
  { value: "none", label: "Not a transfer" },
];

function shortDay(iso: string) {
  return new Date(`${iso}T00:00:00`).toLocaleDateString("en-IN", { day: "numeric", month: "short" });
}

function Row({ t }: { t: TransferIn }) {
  const set = usePlannerMutation(
    ({ purpose }: { purpose: TransferPurpose }) => movesApi.setPurpose(t.txn_id, purpose),
    [keys.transfers, keys.moves],
    { success: "Updated" },
  );
  // "mixed" (savings, then card money) has no chip of its own: neither is picked until one is chosen.
  const value = (t.purpose === "mixed" ? "" : t.purpose) as TransferPurpose;
  const split =
    t.purpose === "mixed"
      ? `${formatINR(t.savings_paise)} savings + ${formatINR(t.card_paise)} card`
      : t.tapped
        ? "matched to your tap"
        : null;
  return (
    <li className="ledger-row block px-4 py-3.5 md:px-5">
      <div className="flex items-baseline justify-between gap-3 text-[17px] md:text-[15px]">
        <span>
          {formatINR(t.amount_paise)} into {t.account_name}
        </span>
        <span className="text-[15px] text-muted-foreground md:text-[13px]">{shortDay(t.occurred_on)}</span>
      </div>
      {split && <p className="m-0 mt-0.5 text-[15px] text-muted-foreground md:text-[13px]">{split}</p>}
      <ChipGroup
        label={`What the ${formatINR(t.amount_paise)} was for`}
        value={value}
        onChange={(purpose) => !set.isPending && set.mutate({ purpose })}
        options={OPTIONS}
        className="mt-2.5"
      />
    </li>
  );
}

/** Money seen arriving in the reserve that nobody has confirmed yet, and what joy guessed each was
 * for (savings first). Picking a chip confirms it, and it drops off the card. */
export function TransfersIn() {
  const { data } = useTransfers();
  const open = data?.filter((t) => !t.confirmed) ?? [];
  if (!open.length) return null;
  return (
    <section aria-labelledby="transfers-in-h">
      <h2 id="transfers-in-h" className="section-head">
        Money moved to {open[0].account_name}
      </h2>
      <ul className="glass m-0 list-none overflow-hidden rounded-2xl p-0">
        {open.slice(0, 5).map((t) => (
          <Row key={t.txn_id} t={t} />
        ))}
      </ul>
    </section>
  );
}
