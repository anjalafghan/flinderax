// Today's second read: the alerts, the week's ticks and the life line, all worded by the server.
import { useQuery } from "@tanstack/react-query";

import api from "@/services/api";
import type { TodayOut } from "@/services/generated";

export const todayKey = ["today"] as const;

export const getToday = () => api.get<TodayOut>("/api/today").then((r) => r.data);

export const useToday = () => useQuery({ queryKey: todayKey, queryFn: getToday });
