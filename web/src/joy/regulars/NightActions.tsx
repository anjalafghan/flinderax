import { useState } from "react";
import { useBusy } from "../components/useBusy";
import { deleteNight } from "./api";
import { apiMessage, rupeesFromLabel } from "./days";
import { EditAmount } from "./EditAmount";

/** Edit price and place, or undo, one night on the regular's page. `onChange` runs after the server has it. */
export function NightActions({
  visitId,
  amount,
  place,
  onChange,
}: {
  visitId: number;
  /** The amount as shown ("₹1,200"). */
  amount: string;
  /** Where we went when it was not the usual place; blank otherwise. */
  place: string;
  onChange: () => void;
}) {
  const [editing, setEditing] = useState(false);
  const [error, setError] = useState("");
  const { busy, run } = useBusy();
  if (editing)
    return (
      <EditAmount
        visitId={visitId}
        initial={rupeesFromLabel(amount)}
        initialPlace={place}
        onCancel={() => setEditing(false)}
        onSaved={() => {
          setEditing(false);
          onChange();
        }}
      />
    );
  return (
    <>
      <button
        type="button"
        className="btn btn-quiet"
        disabled={busy}
        onClick={() => setEditing(true)}
      >
        Edit price or place
      </button>{" "}
      <button
        type="button"
        className="btn btn-quiet"
        disabled={busy}
        onClick={() => {
          if (
            !window.confirm("Undo this night? It and its photo will be removed.")
          )
            return;
          void run(async () => {
            setError("");
            try {
              await deleteNight(visitId);
              onChange();
            } catch (e) {
              setError(apiMessage(e));
            }
          });
        }}
      >
        Undo
      </button>
      {error && (
        <p className="np-err" role="alert">
          {error}
        </p>
      )}
    </>
  );
}
