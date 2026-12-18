import * as React from "react";
import { Input } from "@/components/ui/input";
import { cn } from "@/utils/cn";

/** Rupee text input. Its value goes to the server as typed; the server turns it into paise. */
export const MoneyInput = React.forwardRef<
  HTMLInputElement,
  React.InputHTMLAttributes<HTMLInputElement>
>(({ className, ...props }, ref) => (
  <Input
    ref={ref}
    inputMode="decimal"
    placeholder="0"
    autoComplete="off"
    className={cn("font-medium tabular-nums", className)}
    {...props}
  />
));
MoneyInput.displayName = "MoneyInput";
