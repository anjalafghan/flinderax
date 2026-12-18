import { Link } from "react-router-dom";

import { Panel } from "@/components/ui/panel";
import { IncomeSection } from "./IncomeSection";
import { SettingsSection } from "./SettingsSection";

/** Money › Plan (`/money/plan`, S5-R12): income and the money settings (accounts moved to Accounts), one column (borrow B3). */
export default function PlanPage() {
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
      <Panel as="div">
        <p className="m-0 text-body-md text-muted-foreground">
          Accounts are added and edited under{" "}
          <Link to="/money/accounts#new-account" className="font-semibold text-foreground underline underline-offset-4">
            Money › Accounts
          </Link>
          .
        </p>
      </Panel>
      <IncomeSection />
      <SettingsSection />
    </div>
  );
}
