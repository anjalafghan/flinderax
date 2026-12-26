import { createContext, useContext } from "react";

export interface BookNow {
  /** Turns the book to a page by key ("m11" is November). */
  open: (key: string) => void;
  /** True once the page lies still, so what is on it may move. */
  lies: boolean;
}

/** Given by the book to whatever is on its pages. */
export const OpenBook = createContext<BookNow>({ open: () => {}, lies: false });
export const useBook = () => useContext(OpenBook);
