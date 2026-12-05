import { AnimatedThemeToggler } from "@/components/ui/animated-theme-toggler";
import { useTheme } from "@/context/ThemeContext";
import { cn } from "@/utils/cn";

/**
 * Light and dark, switched with Magic UI's Animated Theme Toggler: the new appearance spreads out
 * from the button in a circle. The app's theme context owns the choice and keeps it.
 */
export function ModeToggle({ className }: { className?: string }) {
  const { theme, setTheme } = useTheme();
  const dark = theme === "dark";
  return (
    <AnimatedThemeToggler
      theme={theme}
      onThemeChange={(next) => {
        // The toggler flips the "dark" class itself; keep "light" in step for the theme's CSS.
        const root = document.documentElement;
        root.classList.remove("light", "dark");
        root.classList.add(next);
        setTheme(next);
      }}
      duration={550}
      aria-label={dark ? "Switch to light appearance" : "Switch to dark appearance"}
      title={dark ? "Light appearance" : "Dark appearance"}
      className={cn(
        "inline-flex h-11 w-11 items-center justify-center rounded-full text-tint hover:bg-fill [&_svg]:h-[21px] [&_svg]:w-[21px]",
        className,
      )}
    />
  );
}
