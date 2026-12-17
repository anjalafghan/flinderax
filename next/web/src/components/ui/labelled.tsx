import type { ReactNode } from "react";

export type FieldProps = { id: string; "aria-invalid"?: boolean; "aria-describedby"?: string };

/** A label over its input, and the refusal about it under it (tied by `aria-describedby`). */
export function Labelled({ id, label, error, children }: { id: string; label: string; error?: string | null; children: (p: FieldProps) => ReactNode }) {
  const errorId = `${id}-error`;
  return (
    <div className="flex min-w-0 flex-col gap-1 text-label-sm text-muted-foreground">
      <label htmlFor={id}>{label}</label>
      {children({ id, ...(error ? { "aria-invalid": true, "aria-describedby": errorId } : {}) })}
      {error && (
        <p id={errorId} role="alert" className="m-0 text-body-sm text-accent-red">
          {error}
        </p>
      )}
    </div>
  );
}
