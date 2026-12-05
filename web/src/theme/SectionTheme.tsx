import { useEffect, type ReactNode } from "react";
import { useSection } from "./useSection";

/** Marks the current tab on <html data-section>, so styles can tell which part of the app is open. */
export function SectionTheme({ children }: { children: ReactNode }) {
  const { section } = useSection();

  useEffect(() => {
    document.documentElement.dataset.section = section;
  }, [section]);

  return <>{children}</>;
}
