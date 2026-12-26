import { useState } from "react";
import { toast } from "@/components/ui/toast";
import { useBusy } from "../components/useBusy";
import { setNightAmount } from "./api";
import { apiMessage, parseRupees } from "./days";

/** Fix what a night we went to cost. `onSaved` runs after the server has it. */
export function EditAmount({
  visitId,
  initial,
  initialPlace,
  onSaved,
  onCancel,
}: {
  visitId: number;
  initial: string;
  /** Where we went, when it was not the regular's own place. Leave out to hide the place box. */
  initialPlace?: string;
  onSaved: () => void;
  onCancel?: () => void;
}) {
  const { busy, run } = useBusy();
  const [value, setValue] = useState(String(initial));
  const [place, setPlace] = useState(initialPlace ?? "");
  const [error, setError] = useState("");
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const n = parseRupees(value);
    if (n === null || n === "")
      return setError("Spent should be a number, like 300.");
    void run(async () => {
      setError("");
      try {
        await setNightAmount(
          visitId,
          n,
          initialPlace === undefined ? undefined : place.trim().slice(0, 80),
        );
        toast.success("Saved");
        onSaved();
      } catch (err) {
        setError(apiMessage(err));
      }
    });
  };
  return (
    <form className="reg-else-form" onSubmit={submit} noValidate>
      {error && (
        <p className="np-err" role="alert">
          {error}
        </p>
      )}
      <label>
        Spent
        <input
          type="text"
          inputMode="numeric"
          autoComplete="off"
          value={value}
          onChange={(e) => setValue(e.target.value)}
        />
      </label>
      {initialPlace !== undefined && (
        <label>
          Where
          <input
            type="text"
            maxLength={80}
            autoComplete="off"
            placeholder="the usual place"
            value={place}
            onChange={(e) => setPlace(e.target.value)}
          />
        </label>
      )}
      <button type="submit" className="btn btn-ink" disabled={busy}>
        Save
      </button>
      <button
        type="button"
        className="btn btn-quiet"
        onClick={() => {
          setValue(String(initial));
          setPlace(initialPlace ?? "");
          setError("");
          onCancel?.();
        }}
      >
        {onCancel ? "Cancel" : "Reset"}
      </button>
    </form>
  );
}
