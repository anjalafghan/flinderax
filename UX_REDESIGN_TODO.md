# Joy UX redesign

## Findings and design intent

The live Today screen puts a large safe-to-spend figure, six money moves, stale balance and statement warnings, upcoming bills, spending, relationship spending, rewards, and long-term habits in one continuous feed. The Money page adds detailed statement analysis and merchant-level rows. The date jar exposes many independent filters before the main action. Useful data and actions are present, but the first decision is hard to find and the amount of detail can make the experience feel demanding.

Use the supplied Apple design principles as the bar: make the next useful action obvious, show data freshness beside financial estimates, keep familiar navigation consistent, let advanced controls stay available without dominating the first screen, support small screens and reduced motion, and add character only where it helps.

## Implementation checklist

- [x] Make Today read as a calm decision surface: keep the safe-to-spend estimate prominent but less oversized, with confidence, freshness, and a direct balance-update path.
- [x] Keep the first three actions immediately visible, distinguish urgency, and disclose the rest on demand without losing access to any action.
- [x] Bring page width, heading rhythm, supporting copy, and keyboard focus treatment into a consistent system across the main sections.
- [x] Make the date jar's first draw simple, with its full set of preferences still available when wanted and a live summary of the current choices.
- [x] Keep the money flow, savings rate, categories, and leading payees in the first view; disclose the remaining payees and supporting patterns on demand.
- [x] Preserve keyboard access and screen-reader labels; the new disclosure uses native `details`/`summary`, and the project-wide reduced-motion rules remain in effect. Layouts use responsive sizing and narrow-screen wrapping/ellipsis.
- [x] Build the web app and type-check it successfully.
