import { useQuery } from "@tanstack/react-query";
import { useRef } from "react";
import { usePost } from "@/hooks/usePost";
import api from "@/services/api";
import type { HabitAction, HabitBoard } from "@/services/generated";

const path = "/api/week/habits";
export const habitKey = ["personal-habits"] as const;

export function useHabitBoard() {
  // Re-read on returning from Us even inside the usual 30-second cache window.
  return useQuery({ queryKey: habitKey, staleTime: 0, queryFn: () => api.get<HabitBoard>(path).then(r => r.data) });
}

export function useHabitWrite() {
  const write = usePost<HabitAction, HabitBoard>(habitKey);
  const sending = useRef(false);
  return {
    ...write,
    /** One at a time: a tap while another is being saved does nothing. So a check-in button is never
     *  disabled while it saves, which would drop the keyboard's place on the page. */
    submit: (body: HabitAction, onSuccess?: () => void) => {
      if (sending.current) return;
      sending.current = true;
      void write.send(path, body).then(ok => { sending.current = false; if (ok) onSuccess?.(); });
    },
  };
}
