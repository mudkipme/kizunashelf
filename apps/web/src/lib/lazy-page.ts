import { type ComponentType, createElement, lazy, type ReactNode, useState } from "react";

/// Set while a reload is being tried for a page that would not load.
const reloadedKey = "kizunashelf.page-reload";

/// A page, plus a way to begin fetching it before it is rendered.
export type LazyPage = (() => ReactNode) & { preload: () => void };

/**
 * `React.lazy` for a route page, with two differences.
 *
 * It can be preloaded, and a page that has already arrived renders at once:
 * `React.lazy` would still suspend the first time, putting up the loading frame
 * for a page that is ready.
 *
 * It also survives an upgrade of the server behind an open tab. Page chunks are
 * named by content hash, so a tab opened before the upgrade asks for files that
 * no longer exist the first time it visits another page. Only fresh HTML knows
 * the new names, which makes a reload the fix — and the URL has already changed
 * by then, so it lands on the page that was asked for.
 */
export function lazyPage(load: () => Promise<{ default: ComponentType }>): LazyPage {
  let loading: Promise<{ default: ComponentType }> | undefined;
  let loaded: ComponentType | undefined;
  const start = () => {
    loading ??= loadOrReload(load).then((page) => {
      loaded = page.default;
      return page;
    });
    return loading;
  };
  const Suspended = lazy(start);

  function Page() {
    // Chosen once per mount: switching component under a mounted page would
    // remount it and drop its state.
    const [Content] = useState<ComponentType>(() => loaded ?? Suspended);
    return createElement(Content);
  }
  Page.preload = () => {
    // A failure is reported by the render that needs the page.
    start().catch(() => {});
  };
  return Page;
}

/**
 * Reloads at most once per failure: if the page still won't load afterwards the
 * problem is something else, and the error belongs on screen. Offline is left
 * alone too, since reloading would trade the app for the browser's error page.
 */
export async function loadOrReload<T>(
  load: () => Promise<T>,
  reload: () => void = () => window.location.reload(),
): Promise<T> {
  try {
    const page = await load();
    rememberReload(false);
    return page;
  } catch (error) {
    if (!navigator.onLine || reloadTried() || !rememberReload(true)) throw error;
    reload();
    // Keeps the loading frame up until the document is replaced.
    return new Promise<T>(() => {});
  }
}

function reloadTried(): boolean {
  try {
    return window.sessionStorage.getItem(reloadedKey) !== null;
  } catch {
    return false;
  }
}

/** Whether the note was kept. Without it a reload could repeat forever. */
function rememberReload(tried: boolean): boolean {
  try {
    if (tried) window.sessionStorage.setItem(reloadedKey, "1");
    else window.sessionStorage.removeItem(reloadedKey);
    return true;
  } catch {
    return false;
  }
}
