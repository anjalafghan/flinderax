import { lazy, Suspense } from 'react'
import { useOutbox } from '@/hooks/useOutbox'
import { RouteBoundary } from '@/components/ui/route-boundary'
import { Routes, Route, Navigate, Outlet, useLocation } from 'react-router-dom'
import ProtectedRoute from './components/layout/ProtectedRoute'
import { TabBar } from './components/layout/Header'
import { PageSkeleton } from './components/ui/skeleton'
import { useAuth } from './context/AuthContext'
import { SectionTheme } from './theme/SectionTheme'
import { Toaster } from './components/ui/toaster'

// Lazy load pages for code splitting
const AccountPage = lazy(() => import('./pages/AccountPage'))
const AuthPage = lazy(() => import('./pages/AuthPage'))
const DashboardPage = lazy(() => import('./pages/DashboardPage'))
const CardsPage = lazy(() => import('./pages/CardsPage'))
const CreateCardPage = lazy(() => import('./pages/CreateCardPage'))
const CardDetailsPage = lazy(() => import('./pages/CardDetailsPage'))
const AccountsPage = lazy(() => import('./pages/AccountsPage'))
const PlanPage = lazy(() => import('./pages/PlanPage'))
const WorkingPage = lazy(() => import('./pages/WorkingPage'))
const WhatIfPage = lazy(() => import('./pages/WhatIfPage'))
const SpendingPage = lazy(() => import('./pages/SpendingPage'))
const MoneyPage = lazy(() => import('./pages/MoneyPage'))
const SortPayeesPage = lazy(() => import('./pages/SortPayeesPage'))
const DatesApp = lazy(() => import('./joy/DatesApp'))
const EnvelopePage = lazy(() => import('./joy/pages/EnvelopePage'))
const ReviewPage = lazy(() => import('./pages/ReviewPage'))
const LifePage = lazy(() => import('./pages/LifePage'))
const GlancePage = lazy(() => import('./pages/GlancePage'))
const CheckInPage = lazy(() => import('./pages/CheckInPage'))
const HealthPage = lazy(() => import('./pages/HealthPage'))
const RewardsPage = lazy(() => import('./pages/RewardsPage'))
const PeoplePage = lazy(() => import('./pages/PeoplePage'))
const PersonPage = lazy(() => import('./pages/PersonPage'))
const WorkPage = lazy(() => import('./pages/WorkPage'))
const WeekPage = lazy(() => import('./pages/WeekPage'))
const YearPage = lazy(() => import('./pages/YearPage'))
const WeddingPage = lazy(() => import('./pages/WeddingPage'))

function App() {
  const { isAuthenticated } = useAuth()
  useOutbox(isAuthenticated)
  const { pathname } = useLocation()
  // Below lg the tab bar sits at the bottom, so pages leave room for it; from lg the sidebar takes the left edge.
  const showTabs = isAuthenticated && pathname !== '/auth'

  return (
    <SectionTheme>
      <div className={showTabs ? 'relative isolate pb-[calc(4.75rem+env(safe-area-inset-bottom))] lg:pb-0 lg:pl-60' : undefined}>
      <Suspense fallback={<PageSkeleton />}>
        <Routes>
          <Route
            path="/auth"
            element={isAuthenticated ? <Navigate to="/" replace /> : <AuthPage />}
          />
          {/* Public: the envelope a date arrives in. No login, no app chrome. */}
          <Route path="/joy/e/:token" element={<EnvelopePage />} />
          {/* Everything below needs a login. */}
          <Route
            element={
              <ProtectedRoute>
                <RouteBoundary resetKey={pathname}>
                  <Outlet />
                </RouteBoundary>
              </ProtectedRoute>
            }
          >
            <Route path="/" element={<DashboardPage />} />
            <Route path="/account" element={<AccountPage />} />
            <Route path="/cards" element={<CardsPage />} />
            <Route path="/cards/new" element={<CreateCardPage />} />
            <Route path="/cards/:id" element={<CardDetailsPage />} />
            <Route path="/accounts" element={<AccountsPage />} />
            <Route path="/plan" element={<PlanPage />} />
            <Route path="/working" element={<WorkingPage />} />
            <Route path="/what-if" element={<WhatIfPage />} />
            <Route path="/spending" element={<SpendingPage />} />
            <Route path="/money" element={<MoneyPage />} />
            <Route path="/spending/sort" element={<SortPayeesPage />} />
            <Route path="/joy/*" element={<DatesApp />} />
            <Route path="/health" element={<HealthPage />} />
            <Route path="/rewards" element={<RewardsPage />} />
            <Route path="/discipline" element={<Navigate to="/rewards" replace />} />
            <Route path="/people" element={<PeoplePage />} />
            <Route path="/people/:id" element={<PersonPage />} />
            <Route path="/work" element={<WorkPage />} />
            <Route path="/week" element={<WeekPage />} />
            <Route path="/year" element={<YearPage />} />
            <Route path="/wedding/:goalId" element={<WeddingPage />} />
            <Route path="/review" element={<ReviewPage />} />
            <Route path="/life" element={<LifePage />} />
            <Route path="/glance" element={<GlancePage />} />
            <Route path="/checkin" element={<CheckInPage />} />
          </Route>
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </Suspense>
      </div>
      {showTabs && <TabBar />}
      <Toaster />
    </SectionTheme>
  )
}

export default App
