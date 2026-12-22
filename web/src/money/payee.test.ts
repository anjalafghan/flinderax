import { expect, test } from "bun:test";

import { payeeName } from "./payee";

test("the bank's words read as a name", () => {
  for (const [raw, name] of [
    ["UPI/RAHUL DEVIDAS G/648616041441/PAID VIA CRED", "Rahul Devidas G"],
    ["ETERNAL LIMITED", "Eternal Limited"],
    ["MR VINOD ANNA  THAKUR", "Mr Vinod Anna Thakur"],
    ["CRED CLUB", "CRED Club"],
    ["HDFC BANK LTD", "HDFC Bank Ltd"],
    ["FLY.IOFLY.IO", "Fly.iofly.io"],
    ["DTPL Dining", "DTPL Dining"],
    ["Merchant A", "Merchant A"],
    ["*2246", "*2246"],
  ] as const)
    expect(payeeName(raw)).toBe(name);
});
