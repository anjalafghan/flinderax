import { cn } from "@/utils/cn";

/** The padding of a pill button in a card form (a touch-sized row). */
export const buttonPad = (extra?: string) => cn("min-h-11 px-5", extra);
