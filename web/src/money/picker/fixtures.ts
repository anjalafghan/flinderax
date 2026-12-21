// Test data only: the pickers the server sends for the web's tests, written by the Rust test
// `rules::money::picker::tests::the_web_fixtures_are_what_the_server_sends` (UPDATE_GOLDEN=1).
import type { PotChoice } from "@/services/generated";
import raw from "./fixtures.json";

type Fixtures = {
  gift: PotChoice[];
  gift_part_answered: PotChoice[];
  gift_one_way: PotChoice[];
  before: PotChoice[];
  picker: PotChoice[];
  picker_one_way: PotChoice[];
  bank_swiggy: PotChoice[];
  bank_odd_goals: PotChoice[];
  bank_rows: Record<string, PotChoice[]>;
};

export const pickers = raw as unknown as Fixtures;
