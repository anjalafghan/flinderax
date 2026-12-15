import { useNavigate } from "react-router-dom";
import { LogOut } from "lucide-react";

import { useAuth } from "@/context/AuthContext";
import { PillLink, pillClass } from "@/components/ui/panel";
import { DatesSettingsCards } from "@/joy/pages/SettingsPage";
import { BankTexts } from "@/me/BankTexts";
import { Connector } from "@/me/Connector";
import { cn } from "@/utils/cn";
import "@/joy/styles/index.css";
import "@/joy/styles/app.css";
import { Placeholder } from "./Placeholder";

/**
 * Me is mostly still to come. Until then it keeps the Claude connector's tokens and the bank-texts
 * key, the two things the old Settings page did that the Date Jar needs (your partner and settling
 * up: the jar's own settings cards), and signing out.
 */
export default function MePage() {
  const { logout } = useAuth();
  const navigate = useNavigate();
  const signOut = () => {
    logout();
    navigate("/auth");
  };
  return (
    <Placeholder place="Me">
      <div className="mt-6 flex flex-wrap gap-2">
        <PillLink to="/me/health">Health</PillLink>
        <PillLink to="/people">People</PillLink>
      </div>
      <div className="mt-6 flex flex-col gap-6">
        <Connector />
        <BankTexts />
      </div>
      <section aria-label="Partner and Dates" className="mt-6 space-y-3">
        <div className="joy joy-embed">
          <DatesSettingsCards />
        </div>
      </section>
      <button type="button" onClick={signOut} className={cn(pillClass, "mt-6 min-h-10 px-5")}>
        <LogOut className="h-4 w-4" strokeWidth={2} aria-hidden />
        Sign out
      </button>
    </Placeholder>
  );
}
