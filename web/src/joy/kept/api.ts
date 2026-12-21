// Kept's API calls. They use the shared request helpers in ../api.ts (bearer token, 401 -> /auth).
import { errorMessageOf } from "@/services/errors";
import { get, post as postTo, upload, type Go } from "../api";
import {
  budgetBody,
  costBody,
  lineBody,
  moneyBody,
  rateBody,
  rolloverBody,
  whenBody,
  type RolloverChoice,
} from "./helpers";
import type { HistoryView, PlannedView } from "./types";

const BASE = "/api/dates";

const post = <T = Go>(path: string, body: unknown = {}) =>
  postTo<T>(BASE + path, body);

export const keptKey = ["joy", "kept"] as const;

export const getKept = () => get<HistoryView>(`${BASE}/kept`);

// ---- one kept date ----
export const rate = (id: number, rating: number | null, note: string) =>
  post(`/history/${id}`, rateBody(rating, note));
export const setCost = (
  id: number,
  actual: string,
  updateEstimate: boolean,
  cabs: string[],
) => post(`/history/${id}/cost`, costBody(actual, updateEstimate, cabs));
export const setLine = (id: number, line: string) =>
  post(`/history/${id}/line`, lineBody(line));
export const reveal = (id: number) => post(`/history/${id}/reveal`);
/** Backdate (or re-date) a kept date: the day it really happened, "YYYY-MM-DD". */
export const setDay = (id: number, on: string) =>
  post(`/history/${id}/day`, { on });
export const deleteDate = (id: number) => post(`/history/${id}/delete`);
/** Choose the photo that stands for this date (Month, Year and the cover here); null goes back to the oldest. */
export const setHeroPhoto = (id: number, photoId: number | null) =>
  post(`/history/${id}/hero`, {
    photo_id: photoId === null ? "" : String(photoId),
  });
export const deletePhoto = (id: number, photoId: number) =>
  post(`/history/${id}/photos/${photoId}/delete`);
/** Signed `ics_url` / `send_url` in the answer are public links: use them as an href as they are. */
export const setWhen = (ids: string, at: string, cost = "") =>
  post<PlannedView>("/history/when", whenBody(ids, at, cost));
/** The envelope link for this date stops opening. */
export const unshareDate = (id: number) => post(`/history/${id}/unshare`);

/** Multipart `photo`, over XHR so the bar can move: adds one more photo to the date. Resolves with the server's Go. */
export function uploadPhoto(
  id: number,
  file: Blob,
  onProgress: (loaded: number, total: number) => void,
): Promise<Go> {
  const fd = new FormData();
  fd.append("photo", file, "photo.jpg");
  return upload<Go | null>(`${BASE}/history/${id}/photo`, fd, {
    onProgress,
    failMessage: (status, text) =>
      status === 422
        ? (text && errorMessageOf(text, status)) ||
          "That photo couldn’t be used. Try another one."
        : "That didn’t work. Try again?",
  }).then((go) => go ?? { ok: true, to: "/joy/kept" });
}

// ---- budget ----
export const setBudget = (amount: string) =>
  post("/budget", budgetBody(amount));
export const rollover = (choice: RolloverChoice) =>
  post("/budget/rollover", rolloverBody(choice));
export const addSpend = (
  amount: string,
  note: string,
  on: string,
  historyId?: number | null,
) => post("/budget/spend", moneyBody(amount, note, on, historyId));
/** A date we had that never was a slip: straight into Kept (its one-off slip never reaches the jar). */
export const addCustomDate = (d: {
  title: string;
  place: string;
  setting: string;
  on: string;
  cost: string;
}) => post("/history/custom", d);
export const deleteSpend = (id: number) => post(`/budget/spend/${id}/delete`);

// ---- put-backs ----
/** Clears the "drawn and put back" list that rerolling leaves behind. */
export const clearPutbacks = () => post("/putbacks/clear");

// ---- hand-marked days ----
export interface CustomDate {
  slip_id: number;
  title: string;
  kept_on: string[];
  /** Details (notes) have been filled in already. */
  dressed: boolean;
  venue: string;
  area: string;
  notes: string;
  tags: string;
  url: string;
}
export const customKey = ["joy", "custom"] as const;
export const getCustomDates = () => get<CustomDate[]>(`${BASE}/custom`);

/** Details to add to a hand-marked day's slip. Only blanks are filled; the rest is left as it is. */
export interface DressBody {
  notes?: string;
  venue?: string;
  area?: string;
  tags?: string;
  url?: string;
  in_jar?: boolean;
}
export interface Dressed {
  ok: boolean;
  filled: string[];
  kept: string[];
  in_jar: boolean;
}
export const dressCustom = (slipId: number, body: DressBody) =>
  postTo<Dressed>(`${BASE}/slips/${slipId}/dress`, body);
