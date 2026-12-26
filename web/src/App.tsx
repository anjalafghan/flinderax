import { AddProvider } from "@/add/AddButton";
import { lazy, Suspense, useEffect } from "react";
import { Navigate, Outlet, Route, Routes, useLocation } from "react-router-dom";

import { useOutbox } from "@/hooks/useOutbox";
import { RouteBoundary } from "@/components/ui/route-boundary";
import { PageSkeleton } from "@/components/ui/skeleton";
import { Toaster } from "@/components/ui/toaster";
import ProtectedRoute from "@/layout/ProtectedRoute";
import { Nav, TabBar } from "@/layout/Nav";
import { useAuth } from "@/context/AuthContext";
import { SectionTheme } from "@/theme/SectionTheme";
import { loadDates, preloadWhenQuiet } from "@/joy/preload";
import { queryClient } from "@/services/queryClient";

const AuthPage = lazy(() => import("./pages/Auth"));
const loadToday = () => import("./pages/Today");
const loadMoney = () => import("./pages/Money");
const loadSpending = () => import("./pages/Transactions");
const loadMe = () => import("./pages/Me");
const TodayPage = lazy(loadToday);
const MoneyPage = lazy(loadMoney);
const CardsPage = lazy(() => import("./pages/Cards"));
const CardDetailPage = lazy(() => import("./pages/CardDetail"));
const TransactionsPage = lazy(loadSpending);
const PayeesPage = lazy(() => import("./pages/Payees"));
const MoneyAccountsPage = lazy(() => import("./pages/MoneyAccounts"));
const PlanningPage = lazy(() => import("./money/planning/PlanningPage"));
const MoneyBudgetPage = lazy(() => import("./pages/MoneyBudget"));
const SettingsPage = lazy(loadMe);
const HabitsPage = lazy(() => import("./me/Habits"));
const WeekPage = lazy(() => import("./me/pages").then((m) => ({ default: m.WeekPage })));
const TreatsPage = lazy(() => import("./me/pages").then((m) => ({ default: m.TreatsPage })));
const MePlanned = lazy(() => import("./pages/MePlanned"));
const HealthPage = lazy(() => import("./me/Health"));
const ReviewPage = lazy(() => import("./me/Review"));
const PeoplePage = lazy(() => import("./people/People"));
const PersonPage = lazy(() => import("./people/Person"));
const DatesApp = lazy(loadDates);
const EnvelopePage = lazy(() => import("./joy/pages/EnvelopePage"));

/** The signed-in shell: the nav around the page. */
function Shell() {
  const { pathname } = useLocation();
  return (
    <>
      <Nav />
      <RouteBoundary resetKey={pathname}>
        {/* A page's code loads inside the shell, so the menus stay where they are. */}
        <Suspense fallback={<PageSkeleton />}>
          <Outlet />
        </Suspense>
      </RouteBoundary>
    </>
  );
}

function App() {
  const { isAuthenticated } = useAuth();
  useOutbox(isAuthenticated);
  const { pathname } = useLocation();
  // Below lg the tab bar sits at the bottom, so pages leave room for it; from lg the sidebar takes the left edge.
  const showTabs = isAuthenticated && pathname !== "/auth" && !pathname.startsWith("/joy/e/");
  // Signed in: fetch the main places' code once the page has its data, so a tap opens them without waiting.
  useEffect(() => {
    if (!isAuthenticated) return;
    return preloadWhenQuiet(() => queryClient.isFetching() > 0, [loadMoney, loadSpending, loadToday, loadMe]);
  }, [isAuthenticated]);

  return (
    <SectionTheme>
      <AddProvider>
      <div className={showTabs ? "relative isolate pb-[calc(4.75rem+env(safe-area-inset-bottom))] lg:pb-0 lg:pl-60" : undefined}>
        <Suspense fallback={<PageSkeleton />}>
          <Routes>
            <Route path="/auth" element={isAuthenticated ? <Navigate to="/" replace /> : <AuthPage />} />
            {/* Public: the envelope a date arrives in. No login, no app chrome. */}
            <Route path="/joy/e/:token" element={<EnvelopePage />} />
            {/* Everything below needs a login. */}
            <Route
              element={
                <ProtectedRoute>
                  <Shell />
                </ProtectedRoute>
              }
            >
              <Route path="/" element={<TodayPage />} />
              <Route path="/money" element={<MoneyPage />} />
              <Route path="/money/cards" element={<CardsPage />} />
              <Route path="/money/cards/:id" element={<CardDetailPage />} />
              <Route path="/money/accounts" element={<MoneyAccountsPage />} />
              <Route path="/money/planning" element={<PlanningPage />} />
              <Route path="/money/budget" element={<MoneyBudgetPage />} />
              <Route path="/money/transactions" element={<TransactionsPage />} />
              <Route path="/money/transactions/payees" element={<PayeesPage />} />
              <Route path="/money/fixed" element={<Navigate replace to="/money/budget#bills" />} />
              <Route path="/money/goals" element={<Navigate replace to="/money/budget#goals" />} />
              <Route path="/money/plan" element={<Navigate replace to="/money/budget#pay" />} />
              <Route path="/joy/*" element={<DatesApp />} />
              <Route path="/me" element={<HabitsPage />} />
              <Route path="/me/settings" element={<SettingsPage />} />
              <Route path="/me/week" element={<WeekPage />} />
              <Route path="/me/treats" element={<TreatsPage />} />
              <Route path="/me/health" element={<HealthPage />} />
              <Route path="/me/review" element={<ReviewPage />} />
              <Route path="/me/:planned" element={<MePlanned />} />
              <Route path="/people" element={<PeoplePage />} />
              <Route path="/people/:id" element={<PersonPage />} />
            </Route>
            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
        </Suspense>
      </div>
      {showTabs && <TabBar />}
      <Toaster />
      </AddProvider>
    </SectionTheme>
  );
}

export default App;
