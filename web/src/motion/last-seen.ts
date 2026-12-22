// What a figure or a bar showed last time it was on screen, so it can move from there to what it is
// now. In memory only, and forgotten with the login.
const seen = new Map<string, unknown>();

export const lastSeen = <T,>(key: string): T | undefined => seen.get(key) as T | undefined;
export const remember = (key: string, value: unknown): void => void seen.set(key, value);
export const forgetSeen = (): void => seen.clear();
