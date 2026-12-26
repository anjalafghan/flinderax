import { useNavigate } from "react-router-dom";
import { ChevronDown, LogOut } from "lucide-react";
import { useState, type ReactNode } from "react";

import { useAuth } from "@/context/AuthContext";
import { Panel, pillClass } from "@/components/ui/panel";
import { DatesSettingsCards } from "@/joy/pages/SettingsPage";
import { Account } from "@/me/Account";
import { BankTexts } from "@/me/BankTexts";
import { Calendar } from "@/me/Calendar";
import { Connector } from "@/me/Connector";
import { Security } from "@/me/Security";
import { Notifications } from "@/me/Notifications";
import { cn } from "@/utils/cn";
import "@/joy/styles/index.css";
import "@/joy/styles/app.css";

/**
 * Me, Settings (`/me/settings`): the Claude connector's tokens, the bank-texts key, the Dates settings cards
 * (your partner and settling up) and signing out. The rest of Me is its tabs (layout/places.ts).
 */
/** Every setting as one row: what it is, then its page when tapped. One is open at a time. */
const SETTINGS: { label: string; says: string; body: ReactNode }[] = [
  { label: "Notifications", says: "Morning and evening reminders on this device", body: <Notifications /> },
  { label: "Calendar link", says: "Bills and birthdays in your calendar app", body: <Calendar /> },
  {
    label: "Partner and Dates",
    says: "What your partner covers, settling up, leaving",
    body: (
      <div className="joy joy-embed">
        <DatesSettingsCards />
      </div>
    ),
  },
  { label: "Bank texts", says: "The key your iPhone shortcut sends texts with", body: <BankTexts /> },
  { label: "Claude connector", says: "Let Claude read or change your data", body: <Connector /> },
  { label: "Your data", says: "Download everything Joy keeps", body: <Account /> },
  { label: "Password and sessions", says: "Change your password, sign out everywhere", body: <Security /> },
];

export default function MePage() {
  const [open, setOpen] = useState<string | null>(null);
  const { logout } = useAuth();
  const navigate = useNavigate();
  const signOut = () => {
    logout();
    navigate("/auth");
  };
  return (
    <main id="main" tabIndex={-1} className="mx-auto w-full max-w-[1200px] px-4 py-6 md:px-8 md:py-8">
      <div className="flex items-center justify-between gap-3">
        <h1 className="m-0 text-page-title text-foreground">Settings</h1>
        <button type="button" onClick={signOut} className={cn(pillClass, "min-h-11 px-5")}>
          <LogOut className="h-4 w-4" strokeWidth={2} aria-hidden />
          Sign out
        </button>
      </div>
      <Panel as="div" className="mt-6 divide-y divide-separator p-0 md:p-0">
        {SETTINGS.map((x) => {
          const on = open === x.label;
          const id = `set-${x.label.replace(/\W+/g, "-").toLowerCase()}`;
          return (
            <div key={x.label}>
              <button
                type="button"
                aria-expanded={on}
                aria-controls={id}
                onClick={() => setOpen(on ? null : x.label)}
                className="flex min-h-14 w-full items-center justify-between gap-3 px-4 py-2 text-left md:px-6"
              >
                <span className="flex min-w-0 flex-col">
                  <span className="text-label-md text-foreground">{x.label}</span>
                  <span className="text-body-sm text-muted-foreground">{x.says}</span>
                </span>
                <ChevronDown aria-hidden className={cn("h-4 w-4 shrink-0 text-muted-foreground transition-transform duration-180 ease-state", on && "rotate-180")} />
              </button>
              <div id={id} hidden={!on} className="px-4 pb-4 md:px-6 md:pb-6">
                {on && x.body}
              </div>
            </div>
          );
        })}
      </Panel>
    </main>
  );
}
