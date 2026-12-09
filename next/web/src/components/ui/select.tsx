import * as React from "react";
import { cn } from "@/utils/cn";

const Select = React.forwardRef<
  HTMLSelectElement,
  React.SelectHTMLAttributes<HTMLSelectElement>
>(({ className, ...props }, ref) => (
  <select
    ref={ref}
    className={cn(
      "flex h-11 w-full rounded-[10px] border-0 bg-fill px-3.5 py-2 text-[17px] md:text-[15px] text-foreground placeholder:text-muted-foreground/80 transition-shadow focus-visible:outline-none focus-visible:shadow-[0_0_0_3px_hsl(var(--tint)/0.45)] disabled:cursor-not-allowed disabled:opacity-50 appearance-none bg-[length:12px] bg-[position:right_0.9rem_center] bg-no-repeat pr-9 bg-[image:var(--chevron)]",
      className,
    )}
    {...props}
  />
));
Select.displayName = "Select";

export { Select };
