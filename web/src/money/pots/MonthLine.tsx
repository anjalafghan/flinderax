import { Link } from "react-router-dom";

const NO_REFILL = "no refill set yet";

const link = "text-foreground underline decoration-separator underline-offset-4 transition-colors duration-180 ease-state hover:decoration-foreground";

/** The engine's month sentence; where it says "no refill set yet" that phrase links to Goals, where a date sets a pace. */
export function MonthLine({ text }: { text: string }) {
  const at = text.indexOf(NO_REFILL);
  return (
    <p className="m-0 text-body-md text-foreground">
      {at < 0 ? (
        text
      ) : (
        <>
          {text.slice(0, at)}
          <Link to="/money/goals" viewTransition className={link}>
            {NO_REFILL}
          </Link>
          {text.slice(at + NO_REFILL.length)}
        </>
      )}
    </p>
  );
}
