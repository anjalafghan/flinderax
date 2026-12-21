/**
 * A server payload as the forms send it: a field the server reads as optional may also be sent as
 * `null` (the same as leaving it out), so a form can say "none" without dropping the key. The shape
 * still comes from the generated type, so a renamed or retyped server field fails the typecheck.
 */
export type Sendable<T> = { [K in keyof T]: T[K] | (undefined extends T[K] ? null : never) };
