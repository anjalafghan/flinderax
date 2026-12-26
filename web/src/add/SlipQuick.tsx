import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select } from "@/components/ui/select";
import { CardsSkeleton } from "@/components/ui/skeleton";
import { toast } from "@/components/ui/toast";
import { getSlipForm, keys, saveSlip, type FormView } from "@/joy/api";
import { errText, useBusy } from "@/joy/components/useBusy";
import { formToState, isDuplicateWarning, toPayload } from "@/joy/form";
import { QUEUED_NOTE } from "@/offline";

export default function SlipQuick({ onDone }: { onDone: () => void }) {
  const q = useQuery({ queryKey: keys.slipForm("new"), queryFn: () => getSlipForm(null), retry: false, refetchOnWindowFocus: false });
  if (!q.data) return q.error ? <p role="alert">{errText(q.error)}</p> : <CardsSkeleton label="Opening the slip" rows={[3]} />;
  return <Draft view={q.data} onDone={onDone} />;
}

function Draft({ view, onDone }: { view: FormView; onDone: () => void }) {
  const [s, set] = useState(() => formToState(view));
  const [error, setError] = useState("");
  const { busy, run } = useBusy();
  const navigate = useNavigate();
  const qc = useQueryClient();
  const save = (again: boolean) => void run(async () => {
    try {
      const result = await saveSlip(null, { ...toPayload(s), ...(again ? { allow_duplicate: true } : {}) });
      if (!result.ok) return setError(result.form.error);
      for (const queryKey of [keys.slips, keys.jar, keys.summary, keys.slipForm("new")]) void qc.invalidateQueries({ queryKey });
      if (result.go.queued) toast.info(QUEUED_NOTE);
      else toast.success("In the jar.");
      onDone();
    } catch (e) { setError(errText(e)); }
  });
  const more = () => {
    const { title, est_cost, duration } = s;
    navigate("/joy/slips/new", { replace: true, state: { slipDraft: { title, est_cost, duration } } });
    onDone();
  };
  return (
    <form className="flex flex-col gap-4 text-label-md" onChange={() => setError("")} onSubmit={e => { e.preventDefault(); save(false); }}>
      <label>The idea<Input required maxLength={120} value={s.title} onChange={e => set({ ...s, title: e.target.value })} /></label>
      <label>Cost for both of us<Input required type="number" min={0} step={1} inputMode="numeric" placeholder={view.currency + " · 0 if free"} value={s.est_cost} onChange={e => set({ ...s, est_cost: e.target.value })} /></label>
      <label>How long<Select value={s.duration} onChange={e => set({ ...s, duration: e.target.value })}>
        {view.durations.map(o => <option key={o.value} value={o.value}>{o.label}</option>)}
      </Select></label>
      {error && <p role="alert" className="text-body-sm text-accent-red">{error}</p>}
      <div className="flex flex-wrap justify-end gap-2">
        <Button variant="outline" type="button" disabled={busy} onClick={more}>Add more</Button>
        {isDuplicateWarning(error) ? <Button type="button" variant="solid" disabled={busy} onClick={() => save(true)}>Save it anyway</Button>
          : <Button type="submit" variant="solid" disabled={busy || !s.title.trim()}>Save</Button>}
      </div>
    </form>
  );
}
