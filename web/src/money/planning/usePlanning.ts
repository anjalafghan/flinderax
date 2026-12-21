import { useQuery } from "@tanstack/react-query";
import api from "@/services/api";
import type { PlanningOut } from "@/services/generated";
import { moneyKeys } from "../api";

export const usePlanning = () =>
  useQuery({
    queryKey: [...moneyKeys.plan, "planning"],
    queryFn: () => api.get<PlanningOut>("/api/money/planning").then((r) => r.data),
  });
export const months = (t: number | null) => (t == null ? "Unknown" : `${(t / 10).toFixed(1)} months`);
