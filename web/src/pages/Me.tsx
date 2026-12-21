import { PersonalOverview } from "@/money/pots/Overview";
import { useNavigate } from "react-router-dom";
import { LogOut } from "lucide-react";

import { useAuth } from "@/context/AuthContext";
import { pillClass } from "@/components/ui/panel";
import { DatesSettingsCards } from "@/joy/pages/SettingsPage";
import { Account } from "@/me/Account";
import { BankTexts } from "@/me/BankTexts";
import { Calendar } from "@/me/Calendar";
import { Connector } from "@/me/Connector";
import { Security } from "@/me/Security";
import { Notifications } from "@/me/Notifications";
import { WeekCard } from "@/me/WeekCard";
import { cn } from "@/utils/cn";
import "@/joy/styles/index.css";
import "@/joy/styles/app.css";

/**
 * Me, Settings (`/me`): the Claude connector's tokens, the bank-texts key, the Dates settings cards
 * (your partner and settling up) and signing out. The rest of Me is its tabs (layout/places.ts).
 */
export default function MePage() {
  const { logout } = useAuth();
  const navigate = useNavigate();
  const signOut = () => {
    logout();
    navigate("/auth");
  };
  return (
    <main id="main" tabIndex={-1} className="mx-auto w-full max-w-[1200px] px-4 py-6 md:px-8 md:py-8">
      <PersonalOverview />
      <h1 className="m-0 text-page-title text-foreground">Settings</h1>
      <div className="mt-6 flex flex-col gap-6">
        <WeekCard />
        <Notifications />
        <Calendar />
        <Connector />
        <BankTexts />
        <Account />
        <Security />
      </div>
      <section aria-label="Partner and Dates" className="mt-6 space-y-3">
        <div className="joy joy-embed">
          <DatesSettingsCards />
        </div>
      </section>
      <button type="button" onClick={signOut} className={cn(pillClass, "mt-6 min-h-11 px-5")}>
        <LogOut className="h-4 w-4" strokeWidth={2} aria-hidden />
        Sign out
      </button>
    </main>
  );
}
