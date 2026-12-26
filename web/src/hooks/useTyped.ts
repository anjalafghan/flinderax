import { useState, type SyntheticEvent } from "react";

/** A choice made with a button (Paid or Received, how often) is as much an answer as a typed one. */
export const isChoice = (e: SyntheticEvent) => e.target instanceof Element && e.target.closest("form button[aria-pressed]") !== null;

/** Whether anything in a form has been changed, and the props that notice it. */
export function useTyped() {
  const [typed, setTyped] = useState(false);
  return {
    typed,
    watch: {
      onChangeCapture: () => setTyped(true),
      onClickCapture: (e: SyntheticEvent) => {
        if (isChoice(e)) setTyped(true);
      },
    },
  };
}
