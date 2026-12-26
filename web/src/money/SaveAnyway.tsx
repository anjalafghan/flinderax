import { pillClass } from "@/components/ui/panel";
import { cn } from "@/utils/cn";

/**
 * Beside a form's Save once the server says the entry looks like one already here: saves it all the
 * same, and joy remembers that both are real. Nothing at any other time.
 */
export function SaveAnyway({ write }: { write: { twice: boolean; isPending: boolean; submitAnyway: () => void } }) {
  if (!write.twice) return null;
  return (
    <button type="button" className={cn(pillClass, "surface-enter min-h-11 px-5")} disabled={write.isPending} onClick={write.submitAnyway}>
      Both are real, save
    </button>
  );
}
