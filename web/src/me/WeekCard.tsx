/** A Me sub-page's frame. */
export function MePage({ children }: { children: React.ReactNode }) {
  return (
    <main id="main" tabIndex={-1} className="mx-auto w-full max-w-[1200px] px-4 py-6 md:px-8 md:py-8">
      {children}
    </main>
  );
}
