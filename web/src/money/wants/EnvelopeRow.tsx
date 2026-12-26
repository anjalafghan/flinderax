import { GripVertical } from "lucide-react";
import { useState, type DragEvent } from "react";
import { Bar, Chip, Panel } from "@/components/ui/panel";
import type { EnvelopeOut, EnvelopeStatus } from "@/services/generated";
import { inr } from "../format";

const STATUS: Record<EnvelopeStatus, string> = {
  filling: "Filling",
  paused: "Paused",
  ready: "Ready",
  waiting: "Waiting",
};

type Props = {
  envelope: EnvelopeOut;
  onDropOn: (draggedId: string) => void;
  onEdit: () => void;
};

/** Only the grip drags. The rest of the row opens the form. */
export function EnvelopeRow({ envelope: e, onDropOn, onEdit }: Props) {
  const [over, setOver] = useState(false);
  const drop = (ev: DragEvent) => {
    ev.preventDefault();
    setOver(false);
    const id = ev.dataTransfer.getData("text/plain");
    if (id && id !== e.id) onDropOn(id);
  };
  // Older offline copies have no funding evidence. Never treat the allocation as cash.
  if (e.funded_paise == null) return <Panel as="li">{e.name} · Refresh to see what is saved</Panel>;
  const paused = e.status === "paused";
  return (
    <Panel
      as="li"
      aria-label={e.name}
      onDragOver={(ev) => {
        ev.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={drop}
      className={over ? "flex flex-col gap-2 border-foreground" : "flex flex-col gap-2"}
    >
      <button type="button" aria-label={`Edit want ${e.name}`} aria-haspopup="dialog" className="absolute inset-0 z-10 w-full rounded-card hover:bg-foreground/5" onClick={onEdit} />
      <div className="flex items-start gap-2">
        <span
          role="img"
          aria-label={`Drag ${e.name}`}
          draggable
          onDragStart={(ev) => {
            ev.dataTransfer.setData("text/plain", e.id);
            ev.dataTransfer.effectAllowed = "move";
          }}
          className="relative z-20 -ml-2 hidden h-11 w-11 md:flex shrink-0 cursor-grab items-center justify-center text-muted-foreground active:cursor-grabbing"
        >
          <GripVertical aria-hidden className="h-4 w-4" />
        </span>
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <div className="flex items-baseline justify-between gap-3">
            <h3 className="m-0 truncate text-card-title text-foreground">{e.name}</h3>
            <Chip shade={paused ? "raised" : e.status === "ready" ? 1 : "raised"}>{STATUS[e.status]}</Chip>
          </div>
          <p className="m-0 font-mono text-body-sm tabular-nums text-foreground">
            {inr(e.funded_paise)} of {inr(e.target_paise)}
          </p>
        </div>
      </div>
      <Bar id={`want-${e.id}`} pct={e.target_paise > 0 ? (e.funded_paise / e.target_paise) * 100 : 0} accent={e.status === "ready" ? "emerald" : "ink"} />
      <p className="m-0 text-body-sm text-muted-foreground">{e.line}</p>
    </Panel>
  );
}
