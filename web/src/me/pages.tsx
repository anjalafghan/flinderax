import { Treats } from "./Treats";
import { Week } from "./Week";
import { MePage } from "./WeekCard";

export function WeekPage() {
  return (
    <MePage>
      <Week />
    </MePage>
  );
}

export function TreatsPage() {
  return (
    <MePage>
      <Treats />
    </MePage>
  );
}
