import { IncomeSection } from "./IncomeSection";
import { SettingsSection } from "./SettingsSection";

/** Money › Plan (`/money/plan`, S5-R12): income and the money settings, one column (borrow B3). */
export default function PlanPage() {
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
      <IncomeSection />
      <SettingsSection />
    </div>
  );
}
