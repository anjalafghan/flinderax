import { useState } from "react";

import { pillClass } from "@/components/ui/panel";
import { Select } from "@/components/ui/select";
import { toast } from "@/components/ui/toast";
import { cn } from "@/utils/cn";
import { useFileTxns } from "./api";
import { categoryLabel } from "./categories";
import { CategoryOptions } from "./CategoryOptions";

/** What to do with the payments ticked: one category for all of them. It stays in reach while the list scrolls. */
export function FileMany({ ids, onDone }: { ids: string[]; onDone: () => void }) {
  const file = useFileTxns();
  const [category, setCategory] = useState("");
  const n = ids.length;
  const save = () =>
    file.submit({ txn_ids: ids, category }, () => {
      toast(`Filed ${n} ${n === 1 ? "payment" : "payments"} under ${categoryLabel(category)}`);
      onDone();
    });
  return (
    <div role="group" aria-label="File the chosen payments" className="surface-enter sticky bottom-20 z-10 flex flex-col gap-2 rounded-card border border-foreground bg-card p-3 lg:bottom-4">
      <p aria-live="polite" className="m-0 text-label-md text-foreground">
        {n === 0 ? "Tick the payments to file together" : `${n} chosen`}
      </p>
      <div className="flex gap-2">
        <Select aria-label="Category for the chosen payments" value={category} onChange={(e) => setCategory(e.target.value)} className="h-11 min-w-0 flex-1">
          <option value="">Pick a category</option>
          <CategoryOptions exclude={["uncategorized"]} />
        </Select>
        <button type="button" className={cn(pillClass, "md:min-h-11")} disabled={n === 0 || !category || file.isPending} onClick={save}>
          File
        </button>
        <button type="button" className={cn(pillClass, "md:min-h-11")} onClick={onDone}>
          Cancel
        </button>
      </div>
      {file.error && (
        <p role="alert" className="m-0 text-body-sm text-accent-red">
          {file.error.message}
        </p>
      )}
    </div>
  );
}
