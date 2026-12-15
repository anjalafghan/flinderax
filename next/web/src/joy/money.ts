// Rupee helpers and the settle-up wording. Pure.
import { toPaise as parsePaise } from "@/utils/money";

/** 150000 paise -> "₹1,500". */
export function rupees(paise: number, symbol = "₹"): string {
  return `${symbol}${Math.round(Math.abs(paise) / 100).toLocaleString("en-IN")}`;
}

function groupIndian(d: string): string {
  if (d.length <= 3) return d;
  const head = d.slice(0, -3);
  return `${head.replace(/\B(?=(\d{2})+$)/g, ",")},${d.slice(-3)}`;
}

function groupWestern(d: string): string {
  return d.replace(/\B(?=(\d{3})+$)/g, ",");
}

/**
 * An amount in paise as the Dates API writes it (`Ctx::money`): "Free", "₹1,200", "₹1,230.50",
 * "-₹500"; Indian grouping for ₹, Western for any other currency. `zero` replaces "Free" where a
 * nought reads better ("₹0 spent").
 */
export function datesMoney(paise: number, currency = "₹", zero?: string): string {
  if (paise === 0) return zero ?? "Free";
  const sign = paise < 0 ? "-" : "";
  const abs = Math.abs(paise);
  const digits = String(Math.floor(abs / 100));
  const grouped = currency === "₹" ? groupIndian(digits) : groupWestern(digits);
  const cents = abs % 100;
  return cents === 0
    ? `${sign}${currency}${grouped}`
    : `${sign}${currency}${grouped}.${String(cents).padStart(2, "0")}`;
}

/** "1,500", "₹1500" or "1500.50" -> paise, or null when it isn't a positive-or-zero amount. */
export function toPaise(input: string): number | null {
  const clean = input.replace(/[₹,\s]/g, "");
  if (!/^\d+(\.\d{1,2})?$/.test(clean)) return null;
  return parsePaise(clean);
}

export type Standing = {
  kind: "owed" | "owe" | "square";
  paise: number;
  text: string;
};

/** balance_paise > 0: your partner owes you. < 0: you owe them. */
export function standing(balancePaise: number, symbol = "₹"): Standing {
  if (balancePaise > 0)
    return {
      kind: "owed",
      paise: balancePaise,
      text: `Partner owes you ${rupees(balancePaise, symbol)}`,
    };
  if (balancePaise < 0)
    return {
      kind: "owe",
      paise: -balancePaise,
      text: `You owe ${rupees(balancePaise, symbol)}`,
    };
  return { kind: "square", paise: 0, text: "All square" };
}
