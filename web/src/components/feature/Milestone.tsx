import { useEffect, useRef } from "react";

import { Confetti, type ConfettiRef } from "@/components/ui/confetti";
import { themeColors, useMilestone } from "@/utils/celebrate";

/**
 * Magic UI's Confetti, once per milestone per device: two bursts from the lower corners in the app's
 * colours, over everything and never in the way. Renders nothing until the milestone is new.
 */
export function Milestone({ id, reached }: { id: string | null | undefined; reached: boolean }) {
  const firing = useMilestone(id, reached);
  const ref = useRef<ConfettiRef>(null);

  useEffect(() => {
    if (!firing) return;
    const base = { particleCount: 70, spread: 70, startVelocity: 55, ticks: 220, colors: themeColors() };
    void ref.current?.fire({ ...base, angle: 60, origin: { x: 0, y: 0.9 } });
    void ref.current?.fire({ ...base, angle: 120, origin: { x: 1, y: 0.9 } });
  }, [firing]);

  if (!firing) return null;
  return (
    <Confetti
      ref={ref}
      manualstart
      // The page's CSP allows workers only from its own origin, so confetti draws on the main thread.
      globalOptions={{ resize: true, useWorker: false }}
      aria-hidden
      className="pointer-events-none fixed inset-0 z-[60] size-full"
    />
  );
}
