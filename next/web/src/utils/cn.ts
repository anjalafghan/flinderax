import { type ClassValue, clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

// The type scale in index.css (`text-label-sm`...). tailwind-merge doesn't know these names, so it
// takes them for colours and drops one when a colour follows (`text-label-sm text-foreground` lost
// its size). Naming them as font sizes keeps both. cn.test.ts fails when index.css gains a size
// that is missing here.
const TYPE_SCALE = [
  "hero-title",
  "page-title",
  "section-title",
  "card-title",
  "body-md",
  "body-sm",
  "label-md",
  "label-sm",
  "metric-xl",
  "metric-md",
  "mono-md",
];

const twMerge = extendTailwindMerge({ extend: { classGroups: { "font-size": [{ text: TYPE_SCALE }] } } });

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
