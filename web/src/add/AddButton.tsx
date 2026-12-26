import { Plus } from "lucide-react";
import { lazy, Suspense, useState, type ReactNode } from "react";
import { AddContext, loadAdd, useAddSheet } from "./useAddSheet";

const AddSheet = lazy(loadAdd);
export function AddProvider({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <AddContext.Provider value={{ open: () => setOpen(true) }}>
      {children}
      {open && <Suspense fallback={<span role="status" className="sr-only">Opening…</span>}>
        <AddSheet onClose={() => setOpen(false)} />
      </Suspense>}
    </AddContext.Provider>
  );
}

export function AddButton({ place }: { place: "bar" | "side" }) {
  const { open } = useAddSheet();
  const preload = () => { void loadAdd().catch(() => {}); };
  return (
    <button type="button" aria-label="Add or update" aria-haspopup="dialog" onClick={open}
      onPointerEnter={preload} onTouchStart={preload}
      className={`inline-flex min-h-11 shrink-0 items-center justify-center gap-2 rounded-pill bg-primary text-label-md text-primary-foreground ${place === "bar" ? "col-start-3 row-start-1 size-11 place-self-center" : "px-4"}`}>
      <Plus aria-hidden size={22} />{place === "side" && "Add"}
    </button>
  );
}
