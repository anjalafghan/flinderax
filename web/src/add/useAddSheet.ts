import { createContext, useContext } from "react";

export const AddContext = createContext({ open: () => {} });
export const useAddSheet = () => useContext(AddContext);
export const loadAdd = () => import("./AddSheet");
