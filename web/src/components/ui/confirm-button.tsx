import { useEffect, useState, type ReactNode } from "react";

import { Button, type ButtonProps } from "@/components/ui/button";

/**
 * A button that asks once before it acts: the first tap turns it into "Tap again to …", the
 * second does it. Left alone for a few seconds it goes back. For actions that spend real money.
 */
export function ConfirmButton({
  children,
  confirmLabel,
  onConfirm,
  ...props
}: Omit<ButtonProps, "onClick"> & { children: ReactNode; confirmLabel: ReactNode; onConfirm: () => void }) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const t = setTimeout(() => setArmed(false), 4000);
    return () => clearTimeout(t);
  }, [armed]);
  return (
    <Button
      type="button"
      {...props}
      variant={armed ? "default" : (props.variant ?? "secondary")}
      aria-live="polite"
      onClick={() => {
        if (!armed) return setArmed(true);
        setArmed(false);
        onConfirm();
      }}
    >
      {armed ? confirmLabel : children}
    </Button>
  );
}
