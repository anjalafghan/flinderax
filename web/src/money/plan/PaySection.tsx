import { Link } from "react-router-dom";

import { SectionHead } from "@/components/ui/panel";
import { IncomeSection } from "./IncomeSection";
import { SettingsSection } from "./SettingsSection";

/** Budget › Pay and settings: income and the money settings (accounts are under Accounts). */
export function PaySection() {
  return (
    <section id="pay" aria-labelledby="pay-h" className="flex scroll-mt-32 flex-col gap-4">
      <SectionHead id="pay-h" title="Pay and settings" />
      <p className="m-0 text-body-md text-muted-foreground">
        Accounts are added and edited under{" "}
        <Link to="/money/accounts#new-account" className="inline-flex min-h-11 items-center font-semibold text-foreground underline underline-offset-4">
          Money › Accounts
        </Link>
      </p>
      <div className="grid items-start gap-6 lg:grid-cols-2">
        <IncomeSection />
        <SettingsSection />
      </div>
    </section>
  );
}
