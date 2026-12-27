import type { SyntheticEvent } from "react";

function ignoreWhileClosing(event: SyntheticEvent<HTMLElement>) {
  if (event.currentTarget.dataset.state !== "closed") return;
  event.preventDefault();
  event.stopPropagation();
}

/**
 * Makes an overlay deaf from the moment it starts to close.
 *
 * It stays mounted, and keeps focus, for the length of its exit animation. A
 * double click or a held Enter would otherwise land on it a second time and,
 * say, delete twice. Spread onto a Radix `Content`, which carries `data-state`.
 */
export const closingGuard = {
  onClickCapture: ignoreWhileClosing,
  onKeyDownCapture: ignoreWhileClosing,
  onSubmitCapture: ignoreWhileClosing,
};
