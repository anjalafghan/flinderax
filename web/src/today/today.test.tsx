import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";

import type { Alert, TodayOut, WeekBrief } from "@/services/generated";
import { Alerts } from "./Alerts";
import { LifeLine } from "./LifeLine";
import { WeekTicks } from "./WeekTicks";

afterEach(cleanup);

const week: WeekBrief = { gym_days: 2, gym_target: 3, healthy_days: 4, healthy_target: 5, within_means: true, money_tracked: true, met: 2, run: 0, ticked: true };
export const empty: TodayOut = { alerts: [], week: { ...week, gym_days: 0, healthy_days: 0, met: 0, ticked: false }, treat_jar_paise: null, people_nudge: null, life_line: "A fresh week." };

const wrap = (ui: React.ReactElement) => render(<MemoryRouter>{ui}</MemoryRouter>);

describe("Alerts", () => {
  test("one link per alert, to where it says, with its text verbatim", () => {
    const alerts: Alert[] = [
      { kind: "gap", count: 1, text: "Kotak is ₹7,879 short, back on track by March", to: "/money/accounts#account-kotak" },
      { kind: "question", count: 2, text: "2 withdrawals from Kotak to explain", to: "/money#questions" },
    ];
    wrap(<Alerts alerts={alerts} />);
    const links = screen.getAllByRole("link");
    expect(links.map((l) => l.getAttribute("href"))).toEqual(["/money/accounts#account-kotak", "/money#questions"]);
    expect(screen.getByRole("link", { name: "2 withdrawals from Kotak to explain" })).toBeTruthy();
  });

  test("no alerts, nothing at all", () => {
    const { container } = wrap(<Alerts alerts={[]} />);
    expect(container.textContent).toBe("");
  });
});

describe("WeekTicks", () => {
  test("three ticks, and the treat jar when it is set", () => {
    wrap(<WeekTicks week={week} treatJarPaise={75_000} />);
    expect(screen.getByText("Gym 2 of 3")).toBeTruthy();
    expect(screen.getByText("Ate healthy 4 of 5")).toBeTruthy();
    expect(screen.getByText("Within means")).toBeTruthy();
    expect(screen.getByText("Treat jar ₹750")).toBeTruthy();
    expect(screen.getByRole("link", { name: /week/i }).getAttribute("href")).toBe("/me/week");
  });

  test("an empty TodayOut still shows the ticks, with no treat jar", () => {
    wrap(<WeekTicks week={empty.week} treatJarPaise={empty.treat_jar_paise} />);
    expect(screen.getByText("Gym 0 of 3")).toBeTruthy();
    expect(screen.queryByText(/Treat jar/)).toBeNull();
  });

  test("a treat jar of nothing shows nothing", () => {
    wrap(<WeekTicks week={week} treatJarPaise={0} />);
    expect(screen.queryByText(/Treat jar/)).toBeNull();
  });

  test("money not tracked reads so", () => {
    wrap(<WeekTicks week={{ ...week, money_tracked: false }} treatJarPaise={null} />);
    expect(screen.getByText("not tracked")).toBeTruthy();
  });
});

describe("LifeLine", () => {
  test("the server's sentence, as it is", () => {
    wrap(<LifeLine text="2 of 3 this week, a good-week run of 3, and one friend is due a call." />);
    expect(screen.getByText("2 of 3 this week, a good-week run of 3, and one friend is due a call.")).toBeTruthy();
  });
});
