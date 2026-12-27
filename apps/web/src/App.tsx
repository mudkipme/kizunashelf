import { useQuery } from "@tanstack/react-query";
import { Fragment, Suspense, useEffect, useRef } from "react";
import {
  createBrowserRouter,
  matchRoutes,
  Navigate,
  Route,
  RouterProvider,
  Routes,
  useLocation,
} from "react-router-dom";

import { settingsConfigQuery } from "@/api/queries";
import { DesktopVaultSync } from "@/components/desktop/vault-sync";
import { ErrorBoundary } from "@/components/error-boundary";
import { AppShellFallback } from "@/components/layout/app-frame";
import { VaultChangeSync } from "@/components/vault-change-sync";
import { HistoryPositionProvider } from "@/hooks/use-history-position";
import { isDesktopRuntime } from "@/lib/desktop";
import { activateUiLocale } from "@/lib/i18n";
import { useUiLocale } from "@/lib/language";
import { lazyPage } from "@/lib/lazy-page";
import { useSystemThemeSync } from "@/lib/theme";
import { useVaultSession } from "@/lib/vault-session";

// Pages are lazy-loaded so each route ships as its own chunk; heavy
// page-specific deps (markdown, lightbox, day-picker, dnd-kit) then only load
// on the routes that use them instead of bloating the initial bundle.
const ActivityPage = lazyPage(() =>
  import("@/pages/activity-page").then((m) => ({ default: m.ActivityPage })),
);
const CalendarPage = lazyPage(() =>
  import("@/pages/calendar-page").then((m) => ({ default: m.CalendarPage })),
);
const EntityCreatePage = lazyPage(() =>
  import("@/pages/entity-create-page").then((m) => ({ default: m.EntityCreatePage })),
);
const ImportWizardPage = lazyPage(() =>
  import("@/pages/import-wizard-page").then((m) => ({ default: m.ImportWizardPage })),
);
const QuickCapturePage = lazyPage(() =>
  import("@/pages/quick-capture-page").then((m) => ({ default: m.QuickCapturePage })),
);
const EntityEditPage = lazyPage(() =>
  import("@/pages/entity-edit-page").then((m) => ({ default: m.EntityEditPage })),
);
const EntityPage = lazyPage(() =>
  import("@/pages/entity-page").then((m) => ({ default: m.EntityPage })),
);
const HomePage = lazyPage(() => import("@/pages/home-page").then((m) => ({ default: m.HomePage })));
const LibraryPage = lazyPage(() =>
  import("@/pages/library-page").then((m) => ({ default: m.LibraryPage })),
);
const ListDetailPage = lazyPage(() =>
  import("@/pages/list-detail-page").then((m) => ({ default: m.ListDetailPage })),
);
const ListsPage = lazyPage(() =>
  import("@/pages/lists-page").then((m) => ({ default: m.ListsPage })),
);
const NotFoundPage = lazyPage(() =>
  import("@/pages/not-found-page").then((m) => ({ default: m.NotFoundPage })),
);
const OnboardingPage = lazyPage(() =>
  import("@/pages/onboarding-page").then((m) => ({ default: m.OnboardingPage })),
);
const ReviewPage = lazyPage(() =>
  import("@/pages/review-page").then((m) => ({ default: m.ReviewPage })),
);
const SettingsPage = lazyPage(() =>
  import("@/pages/settings-page").then((m) => ({ default: m.SettingsPage })),
);
const SmartListPage = lazyPage(() =>
  import("@/pages/smart-list-page").then((m) => ({ default: m.SmartListPage })),
);
const StatisticsPage = lazyPage(() =>
  import("@/pages/statistics-page").then((m) => ({ default: m.StatisticsPage })),
);
const YearInReviewPage = lazyPage(() =>
  import("@/pages/year-in-review-page").then((m) => ({ default: m.YearInReviewPage })),
);
const VaultManagerPage = lazyPage(() =>
  import("@/pages/vault-manager-page").then((m) => ({ default: m.VaultManagerPage })),
);

const pageRoutes = [
  { path: "/", page: HomePage },
  { path: "/onboarding", page: OnboardingPage },
  { path: "/settings", page: SettingsPage },
  { path: "/library", page: LibraryPage },
  { path: "/calendar", page: CalendarPage },
  { path: "/activity", page: ActivityPage },
  { path: "/review", page: ReviewPage },
  { path: "/review/:queueId", page: ReviewPage },
  { path: "/statistics", page: StatisticsPage },
  { path: "/statistics/year-in-review", page: YearInReviewPage },
  { path: "/statistics/year-in-review/:year", page: YearInReviewPage },
  { path: "/lists", page: ListsPage },
  { path: "/lists/smart/:id", page: SmartListPage },
  { path: "/lists/:id", page: ListDetailPage },
  { path: "/entities/new", page: QuickCapturePage },
  { path: "/entities/new/manual", page: EntityCreatePage },
  { path: "/entities/import", page: ImportWizardPage },
  { path: "/entities/:id/edit", page: EntityEditPage },
  { path: "/entities/:id", page: EntityPage },
  { path: "*", page: NotFoundPage },
];

// Start on the page being opened right away. It would otherwise wait its turn
// behind the settings request, and the loading frame it then shows is held for a
// moment by React even once the page is ready.
matchRoutes(pageRoutes, window.location.pathname)?.at(-1)?.route.page.preload();

// A data router lets editors block every in-app exit, including history POPs.
// Keep the instance outside React so rerenders never reset its history/blockers.
const router = createBrowserRouter([{ path: "*", element: <AppContent /> }]);

export default function App() {
  if (isDesktopRuntime() && window.location.pathname === "/vault-manager") {
    return (
      <>
        <LocaleSync />
        <Suspense fallback={<main className="h-dvh bg-background" />}>
          <VaultManagerPage />
        </Suspense>
      </>
    );
  }
  return <RouterProvider router={router} />;
}

function AppContent() {
  const vaultSession = useVaultSession();
  return (
    <>
      <LocaleSync />
      <DesktopVaultSync />
      <HistoryPositionProvider>
        <RoutedErrorBoundary key={vaultSession} />
      </HistoryPositionProvider>
    </>
  );
}

// Applies the language preference outside React state: loads/activates the UI
// message catalog and stamps `<html lang>` (browsers pick Han glyph variants by
// the declared language, so a zh-Hant UI must not render under `lang="en"`).
function LocaleSync() {
  const uiLocale = useUiLocale();
  useSystemThemeSync();
  useEffect(() => {
    document.documentElement.lang = uiLocale;
    void activateUiLocale(uiLocale);
  }, [uiLocale]);
  return null;
}

// Wraps the app in an error boundary keyed on the route, so a render-time throw
// degrades to a recoverable message and navigating away clears it.
function RoutedErrorBoundary() {
  const location = useLocation();
  return (
    <ErrorBoundary resetKey={location.pathname}>
      <ConfigGate />
    </ErrorBoundary>
  );
}

function ConfigGate() {
  const location = useLocation();
  const settings = useQuery(settingsConfigQuery());
  const pathname = location.pathname;
  const opened = useRef(false);
  if (settings.data?.vaultExists && !settings.data.error) opened.current = true;

  // Initial failures route to setup. Once opened, keep the mounted screens and
  // drafts through background failures; their reads/writes surface the problem.
  // A vault switch resets this gate through the session key above.
  if (settings.isPending) {
    return <AppShellFallback />;
  }
  if (isDesktopRuntime()) {
    if (!settings.data) {
      return pathname === "/onboarding" ? <AppRoutes /> : <Navigate to="/onboarding" replace />;
    }
  } else if (settings.error && !settings.data) {
    // On the web a settings error is a real server error → settings page.
    return pathname === "/settings" ? <AppRoutes /> : <Navigate to="/settings" replace />;
  }
  // The app config is always present (inline: env on web, the vault switcher on
  // desktop, @AppStorage on iOS), so vault config presence alone gates readiness.
  const configReady = Boolean(settings.data?.vaultExists);
  if (!opened.current && settings.data && !configReady && pathname !== "/onboarding") {
    return <Navigate to="/onboarding" replace />;
  }
  if (
    !opened.current &&
    settings.data?.error &&
    pathname !== "/settings" &&
    pathname !== "/onboarding"
  ) {
    return <Navigate to="/settings" replace />;
  }
  if (configReady && pathname === "/onboarding" && !settings.data?.error) {
    return <Navigate to="/" replace />;
  }

  return (
    <Fragment key={settings.data?.app?.vaultRoot ?? "vault"}>
      <VaultChangeSync />
      <AppRoutes />
    </Fragment>
  );
}

function AppRoutes() {
  return (
    <Suspense fallback={<RouteFallback />}>
      <Routes>
        {pageRoutes.map(({ path, page: Page }) => (
          <Route key={path} path={path} element={<Page />} />
        ))}
      </Routes>
    </Suspense>
  );
}

// Shown while a lazily-loaded page chunk is fetched. The same shell the
// ConfigGate shows, so arriving on a route through either path is one
// continuous frame rather than two different loading screens.
function RouteFallback() {
  const location = useLocation();
  // Onboarding is the one page that renders outside the app frame — it has no
  // vault to put in a sidebar yet — so showing chrome here would flash a
  // sidebar the page itself then takes away.
  if (location.pathname === "/onboarding") {
    return <main className="h-dvh bg-background" />;
  }
  return <AppShellFallback />;
}
