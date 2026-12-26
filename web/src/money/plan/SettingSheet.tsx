import type { ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Sheet } from "@/components/ui/sheet";

export function SettingSheet({ label, hint, control, error, pending, onSubmit, onDone }: {
  label: string;
  hint?: string;
  control: ReactNode;
  error?: string | null;
  pending: boolean;
  onSubmit: (e: React.FormEvent) => void;
  onDone: () => void;
}) {
  return (
    <Sheet title={label} onClose={onDone}>
      <form onSubmit={onSubmit} noValidate aria-label={label} className="flex flex-col gap-3">
        {control}
        {hint && <p className="m-0 text-body-sm text-muted-foreground">{hint}</p>}
        {error && <p role="alert" className="m-0 text-body-sm text-accent-red">{error}</p>}
        <Button type="submit" variant="solid" className="self-end" disabled={pending}>
          Save
        </Button>
      </form>
    </Sheet>
  );
}
