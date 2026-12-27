import { useLayoutEffect, useRef } from "react";
import { useLocation, useNavigationType } from "react-router-dom";

/// Where each history entry's panes were scrolled to, by `entry key + pane`.
/// Outside React because the panes themselves unmount on every navigation.
const positions = new Map<string, number>();

/// How long a restore keeps waiting for content to grow tall enough.
const RESTORE_TIMEOUT_MS = 5000;

/// Anything that means the user has taken over the scroll position.
const TAKEOVER_EVENTS = ["wheel", "touchstart", "pointerdown", "keydown"] as const;

/**
 * Gives an app-owned scroll pane the behavior a browser gives a document: Back
 * and Forward return to where you were, and a new place starts at the top.
 *
 * The browser only does this for the window, which never scrolls here — every
 * page scrolls a pane inside the frame. A `replace` navigation (editing a
 * filter, picking a day) is the same place, so it leaves the position alone.
 *
 * `pane` tells apart several panes showing under one history entry. A page that
 * stays mounted across a push that only changes the query string (paging, moving
 * by a month) keeps its pane where it was, unless `resetOnQuery` says that the
 * query is what the pane shows.
 */
export function useScrollMemory<T extends HTMLElement>(
  pane: string,
  { resetOnQuery = false }: { resetOnQuery?: boolean } = {},
) {
  const ref = useRef<T>(null);
  const { key, pathname } = useLocation();
  const shownPath = useRef(pathname);
  const navigationType = useNavigationType();

  useLayoutEffect(() => {
    const node = ref.current;
    if (!node) return;
    const entry = `${key} ${pane}`;
    const saved = navigationType === "POP" ? positions.get(entry) : undefined;
    if (navigationType === "PUSH" && (resetOnQuery || shownPath.current !== pathname)) {
      node.scrollTop = 0;
    }
    shownPath.current = pathname;

    const remember = () => positions.set(entry, node.scrollTop);
    const track = () => node.addEventListener("scroll", remember, { passive: true });

    let stopRestoring = () => {};
    if (saved === undefined) {
      remember();
      track();
    } else {
      stopRestoring = restore(node, saved, track);
    }
    return () => {
      stopRestoring();
      node.removeEventListener("scroll", remember);
    };
    // Keyed on the history entry alone: everything else read here only describes
    // that entry and how it was reached.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, pane]);

  return ref;
}

/**
 * Scrolls `node` to `top`, now if its content is already there (cached data) or
 * as soon as it has loaded. `onSettled` runs once the position is reached, the
 * user scrolls for themselves, or the wait runs out — and not before, so the
 * positions a half-loaded pane passes through are never the ones remembered.
 */
function restore(node: HTMLElement, top: number, onSettled: () => void): () => void {
  const attempt = () => {
    node.scrollTop = top;
    if (Math.abs(node.scrollTop - top) <= 1) settle();
  };
  const observer = new MutationObserver(attempt);
  const timer = setTimeout(() => settle(), RESTORE_TIMEOUT_MS);
  const stop = () => {
    observer.disconnect();
    clearTimeout(timer);
    for (const event of TAKEOVER_EVENTS) node.removeEventListener(event, settle);
  };
  function settle() {
    stop();
    onSettled();
  }

  observer.observe(node, { childList: true, subtree: true });
  for (const event of TAKEOVER_EVENTS) node.addEventListener(event, settle, { passive: true });
  attempt();
  return stop;
}
