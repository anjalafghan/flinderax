// Server-shaped answers for the Wants tests: the owner's shape (₹28,460 wants = ₹16,000 Dates +
// ₹5,064 envelopes + ₹1,999 wants paid as fixed payments + ₹5,397 personal), two envelopes.
import type { AffordAnswer, EnvelopeOut, TakeBackPreview, WantsOut } from "@/services/generated";

export const envelopeA: EnvelopeOut = {
  id: "a",
  name: "Want A",
  position: 1,
  target_paise: 1_519_200,
  saved_paise: 506_400,
  funded_paise: 506_400,
  monthly_paise: 253_200,
  monthly_set: true,
  wish_by: "2027-03-31",
  ready_by: "2027-03-01",
  ready_word: "March",
  late: null,
  line: "₹2,532 a month · ready in March",
  status: "filling",
  this_month_paise: 253_200,
  moved_this_period_paise: 0,
  repeat_months: null,
};

export const envelopeB: EnvelopeOut = {
  ...envelopeA,
  id: "b",
  name: "Want B",
  position: 2,
  saved_paise: 700_000,
  funded_paise: 700_000,
  ready_word: "February",
  ready_by: "2027-02-01",
  line: "₹2,532 a month · ready in February",
};

export const wants: WantsOut = {
  allowance_paise: 2_846_000,
  dates_paise: 1_600_000,
  envelopes_paise: 506_400,
  wants_listed_paise: 199_900,
  back_paise: 0,
  personal: {
    paise: 539_700,
    how: {
      terms: [
        { label: "Wants", paise: 2_846_000 },
        { label: "Dates", paise: -1_600_000 },
        { label: "Want goals", paise: -506_400 },
        { label: "Wants paid as fixed payments", paise: -199_900 },
      ],
      result_paise: 539_700,
      result_label: "Personal",
    },
  },
  envelopes: [envelopeA, envelopeB],
  take_backs: [],
  months: [
    { value: "2027-01", word: "January" },
    { value: "2027-02", word: "February" },
  ],
};

export const preview: TakeBackPreview = {
  goal_id: "b",
  name: "Want B",
  amount_paise: 200_000,
  saved_now_paise: 700_000,
  funded_paise: 700_000,
  saved_after_paise: 500_000,
  ready_before: "2027-02-01",
  ready_after: "2027-03-01",
  text: "Take ₹2,000 from Want B? Want B is ready in March, not February.",
  from_account: "Kotak",
  to_account: "HDFC",
};

export const fitsIf: AffordAnswer = {
  verdict: "fits_if",
  headline: "Fits if you pause Want B",
  say: "",
  how: {
    terms: [
      { label: "Personal money free", paise: 300_000 },
      { label: "Pause Want B", paise: 253_200 },
      { label: "Price", paise: -400_000 },
    ],
    result_paise: 153_200,
    result_label: "Left",
  },
  steps: [{ kind: "pause", goal_id: "b", name: "Want B", paise: 253_200, effect: "Want B is ready a month later" }],
  month: null,
  monthly_paise: 0,
  new_envelope: null,
  emi: null,
};

export const notWithin12: AffordAnswer = {
  verdict: "not_within_12",
  headline: "Not within 12 months",
  say: "It would take ₹33,334 a month for 12 months",
  how: {
    terms: [
      { label: "Room over 12 months", paise: 3_000_000 },
      { label: "Price", paise: -40_000_000 },
    ],
    result_paise: -37_000_000,
    result_label: "Short",
  },
  steps: [],
  month: null,
  monthly_paise: 3_333_400,
  new_envelope: null,
  emi: null,
};

/** A fetch that answers GETs from `gets` and records each POST (url, body, Idempotency-Key). */
export function fakeFetch(gets: Record<string, unknown>, postAnswer: (url: string, body: unknown) => unknown | Promise<unknown> = () => ({})) {
  const posts: { url: string; body: unknown; key: string | null }[] = [];
  const fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = new URL(String(input), "http://x").pathname;
    if (init?.method === "POST") {
      const body = JSON.parse(String(init.body));
      posts.push({ url, body, key: new Headers(init.headers).get("Idempotency-Key") });
      return new Response(JSON.stringify(await postAnswer(url, body)), { status: 200 });
    }
    if (!(url in gets)) return new Response("{}", { status: 404 });
    return new Response(JSON.stringify(gets[url]), { status: 200 });
  }) as unknown as typeof globalThis.fetch;
  return { fetch, posts };
}
