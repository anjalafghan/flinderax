/**
 * Marks the page while it is hidden (`data-page-hidden` on <html>) so the stylesheet can pause every
 * running CSS animation: infinite ones (twinkles, sways, breathing seals) keep the compositor busy for
 * nothing when nobody can see them. Looks identical; they carry on from where they stopped.
 */
export function trackPageActivity(doc: Document = document): () => void {
  const apply = () => {
    if (doc.visibilityState === "hidden") doc.documentElement.setAttribute("data-page-hidden", "");
    else doc.documentElement.removeAttribute("data-page-hidden");
  };
  apply();
  doc.addEventListener("visibilitychange", apply);
  return () => doc.removeEventListener("visibilitychange", apply);
}
