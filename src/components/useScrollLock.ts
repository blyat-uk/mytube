import { useEffect } from "react";

/** Dialogs open now. Counted, not flagged: the custom download stacks over the
 *  Add dialog, and closing the top one must not let the feed go. */
let open = 0;

/**
 * Holds the feed still behind a dialog: `<html>` carries `modal-open` while any
 * dialog that calls this is mounted (and `active`), and App.css stops `.content`
 * scrolling under it.
 *
 * Not `.app:has(.modal-backdrop)`, which this replaced: WebKit (macOS, Linux)
 * skips the `:has()` restyle when the removed backdrop holds the focused element
 * and is removed inside its own mousedown -- the Add dialog's input, closed by a
 * press on its backdrop -- so the feed stayed frozen after the dialog had gone.
 * Verified in WebKit 27.2: preventDefault and `:has(> …)` change nothing; a
 * class set from script restyles every time.
 */
export function useScrollLock(active = true) {
  useEffect(() => {
    if (!active) return;
    if (open++ === 0) document.documentElement.classList.add("modal-open");
    return () => {
      if (--open === 0) document.documentElement.classList.remove("modal-open");
    };
  }, [active]);
}
