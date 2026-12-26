import type { AccountOut } from "@/services/generated";
import { categoryLabel } from "../transactions/categories";

export const KINDS = [
  { value: "bank", label: "Bank account" },
  { value: "wallet", label: "Wallet" },
  { value: "cash", label: "Cash" },
  { value: "fd", label: "Fixed deposit" },
  { value: "rd", label: "Recurring deposit" },
] as const;

const kindLabel = (kind: string) => KINDS.find((k) => k.value === kind)?.label ?? kind;

/** "Wallet, texts call it RWallet, payments are Office travel". */
export const accountDetails = (a: AccountOut) =>
  [
    kindLabel(a.kind) + (a.last_4_digits ? ` ending ${a.last_4_digits}` : ""),
    a.text_names && `texts call it ${a.text_names}`,
    a.default_category && `payments are ${categoryLabel(a.default_category)}`,
  ]
    .filter(Boolean)
    .join(", ");
