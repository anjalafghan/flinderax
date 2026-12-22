import { createContext, useContext } from "react";

/** Turns the book to one of its pages by key ("m11" is November). Given by the book to whatever is on its pages. */
export const OpenPage = createContext<(key: string) => void>(() => {});
export const useOpenPage = () => useContext(OpenPage);
