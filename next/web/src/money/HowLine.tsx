import type { How } from "@/services/generated";
import { cn } from "@/utils/cn";
import { howText } from "./format";

export function HowLine({ how, className }: { how: How; className?: string }) {
  return <p className={cn("m-0 break-words font-mono text-label-sm tabular-nums text-muted-foreground", className)}>{howText(how)}</p>;
}
