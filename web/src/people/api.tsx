// People's reads and writes. Every write refreshes every people query (the list and each page).
import { useQuery } from "@tanstack/react-query";

import { usePost } from "@/hooks/usePost";
import api from "@/services/api";
import type { PeopleOut, PersonOut } from "@/services/generated";

export const peopleKey = ["people"] as const;

export const usePeople = () => useQuery({ queryKey: peopleKey, queryFn: () => api.get<PeopleOut>("/api/people").then((r) => r.data) });
export const usePerson = (id: string) =>
  useQuery({ queryKey: [...peopleKey, id], queryFn: () => api.get<PersonOut>(`/api/people/${id}`).then((r) => r.data), retry: false });

/** A write under `/api/people/`. */
export const usePeopleWrite = <T,>() => usePost<T>(peopleKey);

/** "due in 5 days", "due today", "overdue by 2 days"; nothing without a cadence. */
export function dueWords(days: number | null): string | null {
  if (days === null) return null;
  if (days === 0) return "due today";
  const n = Math.abs(days);
  const unit = n === 1 ? "day" : "days";
  return days > 0 ? `due in ${n} ${unit}` : `overdue by ${n} ${unit}`;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** "2026-12-09" as "9 Dec". */
export function shortDay(iso: string): string {
  const [, m, d] = iso.split("-").map(Number);
  return `${d} ${MONTHS[(m ?? 1) - 1]}`;
}
