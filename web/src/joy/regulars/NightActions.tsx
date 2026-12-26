import { useState } from "react";
import { useBusy } from "../components/useBusy";
import { deleteNight } from "./api";
import { apiMessage, rupeesFromLabel } from "./days";
import { EditAmount } from "./EditAmount";

/** Edit price and place, or remove, one night on the regular's page. `onChange` runs after the server has it. */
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
  const [error, setError] = useState("");
  const { busy, run } = useBusy();
  return (
    <>
      <EditAmount
        visitId={visitId}
        initial={rupeesFromLabel(amount)}
        initialPlace={place}
        onSaved={onChange}
      />
      {error && (
        <p className="np-err" role="alert">
          {error}
        </p>
      )}
      <div className="rs-remove">
        <button
          type="button"
          className="btn btn-quiet"
          disabled={busy}
          onClick={() => {
            if (
              !window.confirm("Remove this night? It and its photo will be removed.")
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
          Remove this night
        </button>
      </div>
    </>
  );
}
