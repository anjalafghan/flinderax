import { Moon, Sun } from "lucide-react";

import { useTheme } from "@/context/ThemeContext";
import { cn } from "@/utils/cn";

/** Light and dark. The app's theme context owns the choice and keeps it. */
export function ModeToggle({ className }: { className?: string }) {
  const { theme, setTheme } = useTheme();
  const dark = theme === "dark";
  const Icon = dark ? Sun : Moon;
  return (
    <button
      type="button"
      onClick={() => setTheme(dark ? "light" : "dark")}
      aria-label={dark ? "Switch to light appearance" : "Switch to dark appearance"}
      title={dark ? "Light appearance" : "Dark appearance"}
      className={cn(
        "inline-flex h-11 w-11 items-center justify-center rounded-pill text-foreground transition-colors duration-180 ease-state hover:bg-raised [&_svg]:h-[18px] [&_svg]:w-[18px]",
        className,
      )}
    >
      <Icon strokeWidth={1.9} aria-hidden />
    </button>
  );
}
