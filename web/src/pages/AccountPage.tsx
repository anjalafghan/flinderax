import { useEffect } from "react";
import { Link, useLocation, useNavigate } from "react-router-dom";
import { LogOut, Moon, Sun } from "lucide-react";

import { Header } from "@/components/layout/Header";
import { AccountSection } from "@/components/feature/AccountSection";
import { IngestSetup } from "@/components/feature/IngestSetup";
import { SettingsSection } from "@/pages/PlanPage";
import { useAuth } from "@/context/AuthContext";
import { useTheme } from "@/context/ThemeContext";
import { cn } from "@/utils/cn";
import { DatesSettingsCards } from "@/joy/pages/SettingsPage";
import { ApiTokensCard } from "@/components/feature/ApiTokensCard";
import "@/joy/styles/index.css";
import "@/joy/styles/app.css";
import { PageMain } from "@/components/layout/PageMain";

/** Light or dark, as a segmented control. */
function Appearance() {
  const { theme, setTheme } = useTheme();
  const options = [
    { value: "light", label: "Light", icon: Sun },
    { value: "dark", label: "Dark", icon: Moon },
  ] as const;
  return (
    <div
      role="radiogroup"
      aria-label="Theme"
      className="inline-grid grid-flow-col auto-cols-fr gap-0.5 rounded-[10px] bg-fill p-0.5"
    >
      {options.map((o) => {
        const on = theme === o.value;
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={on}
            onClick={() => setTheme(o.value)}
            className={cn(
              "inline-flex h-9 items-center justify-center gap-2 rounded-[8px] px-6 text-[15px] font-medium",
              on ? "bg-card text-foreground shadow-[0_1px_3px_hsl(0_0%_0%/0.12)]" : "text-muted-foreground",
            )}
          >
            <o.icon className="h-4 w-4" strokeWidth={2} aria-hidden />
            {o.label}
          </button>
        );
      })}
    </div>
  );
}

/** One place for settings: the account, alert forwarding, your partner's date share, and links to the rest. */
export default function AccountPage() {
  const { logout } = useAuth();
  const navigate = useNavigate();
  const { hash } = useLocation();
  // A link like /account#floor lands on that field once the settings have loaded.
  useEffect(() => {
    if (!hash) return;
    let tries = 0;
    const timer = window.setInterval(() => {
      const el = document.getElementById(decodeURIComponent(hash.slice(1)));
      if (el || ++tries > 40) window.clearInterval(timer);
      if (!el) return;
      el.scrollIntoView({ behavior: "smooth", block: "center" });
      if (el instanceof HTMLInputElement) el.focus({ preventScroll: true });
    }, 100);
    return () => window.clearInterval(timer);
  }, [hash]);
  const signOut = () => {
    logout();
    navigate("/auth");
  };
  return (
    <div className="min-h-screen text-foreground">
      <Header />
      <PageMain className="page page-narrow stack">
        <div>
          <h1 className="page-title">Settings</h1>
          <p className="page-sub">
            Appearance, alert forwarding, your partner, and your account.
          </p>
        </div>
        <section aria-labelledby="appearance-h">
          <h2 id="appearance-h" className="section-head">
            Appearance
          </h2>
          <Appearance />
        </section>
        <section aria-labelledby="alerts-h">
          <h2 id="alerts-h" className="section-head">
            Alert forwarding
          </h2>
          <IngestSetup />
        </section>
        <section aria-labelledby="budget-h">
          <h2 id="budget-h" className="section-head">
            Budget settings
          </h2>
          <SettingsSection />
        </section>
        <ApiTokensCard />
        <section aria-label="Partner and Dates" className="space-y-3">
          <div className="joy joy-embed">
            <DatesSettingsCards />
          </div>
        </section>
        <p className="text-sm text-muted-foreground">
          Category rules live with your spending:{" "}
          <Link
            to="/spending"
            className="inline-flex min-h-10 items-center font-medium text-tint no-underline hover:underline md:min-h-0"
          >
            Money › Spending › Rules
          </Link>
          .
        </p>
        <AccountSection />
        <button
          type="button"
          onClick={signOut}
          className="glass inline-flex h-12 w-full items-center justify-center gap-2 rounded-2xl text-[17px] font-medium text-destructive hover:bg-fill/40 md:text-[15px]"
        >
          <LogOut className="h-4 w-4" strokeWidth={2} aria-hidden />
          Sign out
        </button>
      </PageMain>
    </div>
  );
}
