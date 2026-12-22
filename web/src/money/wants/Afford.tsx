import { useState } from "react";

import { pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";
import { AffordSheet } from "./AffordSheet";
import { useWants } from "./api";

/** "Can I afford…?" beside the money it is about: the prices and months it needs are asked for only once it is tapped. */
export function Afford() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className={cn(pillClass, "md:min-h-11")} onClick={() => setOpen(true)}>
        Can I afford…?
      </button>
      {open && <AffordOpen onClose={() => setOpen(false)} />}
    </>
  );
}

function AffordOpen({ onClose }: { onClose: () => void }) {
  const wants = useWants();
  if (wants.error)
    return (
      <p role="alert" className="m-0 w-full text-body-sm text-accent-red">
        That didn't load: {wants.error.message}
      </p>
    );
  return wants.data ? <AffordSheet wants={wants.data} onClose={onClose} /> : null;
}
