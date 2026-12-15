export type Kind = "success" | "error" | "info" | "plain";

export interface Item {
  id: number;
  kind: Kind;
  title: string;
  description?: string;
  action?: { label: string; onClick: () => void };
}

interface Options {
  /** One button on the toast, such as Undo. */
  action?: { label: string; onClick: () => void };
  description?: string;
  /** Milliseconds on screen. Errors stay longer by default, so there is time to read them. */
  duration?: number;
}

let items: Item[] = [];
let nextId = 1;
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());

function show(kind: Kind, title: string, opts: Options = {}) {
  const id = nextId++;
  // At most three at once: the oldest makes room.
  items = [...items.slice(-2), { id, kind, title, description: opts.description, action: opts.action }];
  emit();
  // Errors and toasts with an action stay longer, so there is time to read or undo.
  const ms = opts.duration ?? (kind === "error" || opts.action ? 5000 : 2600);
  setTimeout(() => dismiss(id), ms);
  return id;
}

export function dismiss(id: number) {
  items = items.filter((t) => t.id !== id);
  emit();
}

/** A short note at the top of the screen that goes away on its own. Same calls as before: toast.success(...), toast.error(...). */
export const toast = Object.assign((title: string, opts?: Options) => show("plain", title, opts), {
  success: (title: string, opts?: Options) => show("success", title, opts),
  error: (title: string, opts?: Options) => show("error", title, opts),
  info: (title: string, opts?: Options) => show("info", title, opts),
  dismiss,
});

/** For the Toaster: listen for changes and read the current list. */
export function subscribe(l: () => void) {
  listeners.add(l);
  return () => {
    listeners.delete(l);
  };
}
export const current = () => items;
