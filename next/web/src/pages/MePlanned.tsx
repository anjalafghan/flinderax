import { Navigate, useParams } from "react-router-dom";

import { ME_TABS } from "@/layout/places";
import { Placeholder } from "./Placeholder";

/**
 * A Me tab whose page has not merged yet (This week, Month review, Treats): the tab and its path
 * are real, the page says it is coming. A page that lands adds its own route, which wins over this
 * one (a fixed segment outranks `:planned`). Any other `/me/...` goes back to Settings.
 */
export default function MePlanned() {
  const { planned } = useParams();
  const tab = ME_TABS.find((t) => t.to === `/me/${planned}`);
  if (!tab) return <Navigate to="/me" replace />;
  return <Placeholder place={`Me · ${tab.label}`} />;
}
