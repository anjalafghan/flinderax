import { CloudOff } from "lucide-react";

import { Button } from "@/components/ui/button";

/** A failed load: say so in plain words and offer to try again. */
export function Retry({
  message,
  onRetry,
}: {
  message: string;
  onRetry: () => void;
}) {
  return (
    <div className="flex flex-col items-center gap-2 px-6 py-10 text-center text-[15px] text-muted-foreground">
      <CloudOff className="h-10 w-10 text-muted-foreground/60" strokeWidth={1.5} aria-hidden />
      <p className="m-0">
        {message}{" "}
        <Button
          variant="link"
          className="h-auto p-0 font-semibold"
          onClick={onRetry}
        >
          Try again
        </Button>
      </p>
    </div>
  );
}
