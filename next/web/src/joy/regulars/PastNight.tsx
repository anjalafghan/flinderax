import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { useBusy } from "../components/useBusy";
import { isoToday } from "../kept/helpers";
import { regKeys, skipTo, wentTo } from "./api";
import { apiMessage, parseRupees, skipBody } from "./days";

/** Log a night we went to on any day that has passed: it becomes a kept date on that day. */
export function PastNight({
  regularId,
  usualRaw,
}: {
  regularId: number;
  usualRaw: string;
}) {
  const qc = useQueryClient();
  const { busy, run } = useBusy();
  const [day, setDay] = useState("");
  const [amount, setAmount] = useState(usualRaw);
  const [place, setPlace] = useState("");
  const [error, setError] = useState("");
  const today = isoToday();
  const reset = () => {
    setDay("");
    setPlace("");
    setAmount(usualRaw);
    setError("");
  };
  const done = async () => {
    await Promise.all([
      qc.invalidateQueries({ queryKey: ["joy"] }),
      qc.invalidateQueries({ queryKey: regKeys.spread(String(regularId)) }),
    ]);
    reset();
  };
  const skip = () => {
    if (!day) return setError("Pick the day we skipped.");
    void run(async () => {
      setError("");
      try {
        await skipTo(regularId, skipBody(day));
        await done();
      } catch (err) {
        setError(apiMessage(err));
      }
    });
  };
  return (
    <form
      className="rl-form"
      noValidate
      onSubmit={(e) => {
        e.preventDefault();
        const a = parseRupees(amount);
        if (!day) return setError("Pick the day we went.");
        if (a === null) return setError("Spent should be a number, like 300.");
        void run(async () => {
          setError("");
          try {
            await wentTo(regularId, {
              day,
              amount: a,
              place: place.trim().slice(0, 80),
              back: "",
            });
            await done();
          } catch (err) {
            setError(apiMessage(err));
          }
        });
      }}
    >
      <h2 className="reg-h">Log a night we missed</h2>
      {error && (
        <p className="rs-error" role="alert">
          {error}
        </p>
      )}
      <label>
        The day
        <input
          type="date"
          min="2000-01-01"
          max={today}
          value={day}
          onChange={(e) => setDay(e.target.value)}
        />
      </label>
      <label>
        Somewhere else?
        <input
          type="text"
          maxLength={80}
          autoComplete="off"
          placeholder="the usual place"
          value={place}
          onChange={(e) => setPlace(e.target.value)}
        />
      </label>
      <label>
        Spent
        <input
          type="text"
          inputMode="numeric"
          autoComplete="off"
          value={amount}
          onChange={(e) => setAmount(e.target.value)}
        />
      </label>
      <button type="submit" className="btn btn-ink" disabled={busy}>
        Add to Kept
      </button>{" "}
      <button
        type="button"
        className="btn btn-quiet"
        disabled={busy}
        onClick={skip}
      >
        We skipped it
      </button>{" "}
      <button type="button" className="btn btn-quiet" onClick={reset}>
        Reset
      </button>
    </form>
  );
}
