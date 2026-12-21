import { useSyncExternalStore } from "react";
import { AlertCircle, CheckCircle2, Info } from "lucide-react";

import { current, dismiss, subscribe } from "@/components/ui/toast";
import { cn } from "@/utils/cn";

const ICON = { success: CheckCircle2, error: AlertCircle, info: Info, plain: null };
const TONE = { success: "text-good", error: "text-over", info: "text-tint", plain: "" };

/** Where toasts appear: a stack at the top centre, each in a rounded material capsule. */
export function Toaster() {
  const list = useSyncExternalStore(subscribe, current, current);
  return (
    <div
      aria-live="polite"
      className="pointer-events-none fixed inset-x-0 top-[max(0.75rem,env(safe-area-inset-top))] z-[100] flex flex-col items-center gap-2 px-4"
    >
        {list.map((t) => {
          const Icon = ICON[t.kind];
          return (
            <div
              key={t.id}
              role={t.kind === "error" ? "alert" : "status"}
              className="surface-enter material pointer-events-auto flex w-fit max-w-full items-center sm:max-w-md gap-3 rounded-xl py-2.5 pl-4 pr-2 shadow-[0_10px_30px_-12px_rgb(0_0_0/0.25)]"
            >
              <button
                type="button"
                onClick={() => dismiss(t.id)}
                aria-label={`${t.title}. Dismiss`}
                className="flex min-h-11 min-w-0 flex-1 items-center gap-2.5 py-0.5 text-left"
              >
                {Icon && <Icon className={cn("mt-px size-[18px] shrink-0", TONE[t.kind])} aria-hidden />}
                <span className="min-w-0">
                  <span className="block text-[15px] font-medium leading-5">{t.title}</span>
                  {t.description && (
                    <span className="mt-0.5 block text-[13px] leading-[18px] text-muted-foreground">{t.description}</span>
                  )}
                </span>
              </button>
              {t.action && (
                <button
                  type="button"
                  onClick={() => {
                    dismiss(t.id);
                    t.action!.onClick();
                  }}
                  className="min-h-11 shrink-0 rounded-full bg-fill px-3.5 py-1.5 text-[15px] font-semibold text-tint"
                >
                  {t.action.label}
                </button>
              )}
            </div>
          );
        })}
    </div>
  );
}
