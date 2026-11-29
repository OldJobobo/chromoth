import { useEffect, useRef } from "react";
import type React from "react";

/** Helper to detect active IME composition across browsers/platforms. */
export function isImeComposing(e: KeyboardEvent | React.KeyboardEvent): boolean {
  const native = "nativeEvent" in e ? e.nativeEvent : e;
  return Boolean(native.isComposing || (native as KeyboardEvent).keyCode === 229);
}

interface LayerEntry {
  id: symbol;
  kind: "popover" | "modal";
  isDisabled: () => boolean;
  onEscape: () => void;
  getContainer?: () => HTMLElement | null;
}

const layerStack: LayerEntry[] = [];
let globalKeyListenerAttached = false;

const FOCUSABLE_SELECTOR = [
  'a[href]:not([tabindex="-1"])',
  'button:not([disabled]):not([tabindex="-1"])',
  'input:not([disabled]):not([type="hidden"]):not([tabindex="-1"])',
  'select:not([disabled]):not([tabindex="-1"])',
  'textarea:not([disabled]):not([tabindex="-1"])',
  '[tabindex]:not([tabindex="-1"]):not([disabled])',
].join(", ");

function getFocusableElements(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (el) => !el.hasAttribute("disabled") && el.getAttribute("aria-hidden") !== "true"
  );
}

function getTopModal(): LayerEntry | undefined {
  for (let i = layerStack.length - 1; i >= 0; i--) {
    if (layerStack[i].kind === "modal") return layerStack[i];
  }
  return undefined;
}

function handleGlobalKeyDown(e: KeyboardEvent) {
  if (layerStack.length === 0) return;
  if (isImeComposing(e)) return;

  if (e.key === "Escape") {
    const top = layerStack[layerStack.length - 1];
    if (!top) return;
    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
    if (!top.isDisabled()) {
      top.onEscape();
    }
    return;
  }

  if (e.key === "Tab") {
    const topModal = getTopModal();
    if (!topModal?.getContainer) return;
    const container = topModal.getContainer();
    if (!container) return;

    const focusables = getFocusableElements(container);
    if (focusables.length === 0) {
      e.preventDefault();
      container.focus({ preventScroll: true });
      return;
    }

    const active = document.activeElement as HTMLElement | null;
    const inside = Boolean(active && container.contains(active));
    const first = focusables[0];
    const last = focusables[focusables.length - 1];

    if (!inside) {
      e.preventDefault();
      (e.shiftKey ? last : first).focus({ preventScroll: true });
    } else if (e.shiftKey && (active === first || active === container)) {
      e.preventDefault();
      last.focus({ preventScroll: true });
    } else if (!e.shiftKey && active === last) {
      e.preventDefault();
      first.focus({ preventScroll: true });
    }
  }
}

function pushLayer(entry: LayerEntry) {
  layerStack.push(entry);
  if (!globalKeyListenerAttached && typeof window !== "undefined") {
    window.addEventListener("keydown", handleGlobalKeyDown, true);
    globalKeyListenerAttached = true;
  }
}

function removeLayer(id: symbol) {
  const idx = layerStack.findIndex((entry) => entry.id === id);
  if (idx >= 0) {
    layerStack.splice(idx, 1);
  }
  if (layerStack.length === 0 && globalKeyListenerAttached && typeof window !== "undefined") {
    window.removeEventListener("keydown", handleGlobalKeyDown, true);
    globalKeyListenerAttached = false;
  }
}

/** Returns true when any modal dialog is currently registered on the dismiss stack. */
export function hasOpenModalLayer(): boolean {
  return layerStack.some((entry) => entry.kind === "modal");
}

interface UseDismissablePopoverOptions {
  /** Whether the popup / dropdown / menu is currently open. */
  open: boolean;
  /** Called when the user clicks/taps outside, tabs away, or presses Escape. */
  onClose: () => void;
  /**
   * Returns `true` when `target` belongs to the popover or its trigger button.
   * Any pointerdown or keyboard focus outside this predicate dismisses the popover.
   */
  isInside: (target: EventTarget | null) => boolean;
  /**
   * Optional element to restore keyboard focus to when closed via Escape.
   * Defaults to whichever element was focused when the popover opened.
   */
  returnFocusRef?: React.RefObject<HTMLElement | null>;
}

/**
 * Reliable click-away, focus-away, and LIFO Escape-key dismissal for popovers,
 * menus, and dropdowns.
 *
 * - Shares a LIFO layer stack with `useModalDismiss` so one Escape closes only
 *   the topmost layer.
 * - Restores focus to the surviving trigger element on Escape dismissal so focus
 *   never falls back onto `document.body`.
 * - Closes automatically when keyboard focus moves outside both trigger and menu.
 */
export function useDismissablePopover({
  open,
  onClose,
  isInside,
  returnFocusRef,
}: UseDismissablePopoverOptions): void {
  const onCloseRef = useRef(onClose);
  const isInsideRef = useRef(isInside);
  const returnFocusRefRef = useRef(returnFocusRef);
  onCloseRef.current = onClose;
  isInsideRef.current = isInside;
  returnFocusRefRef.current = returnFocusRef;

  useEffect(() => {
    if (!open) return;

    const triggerEl =
      returnFocusRefRef.current?.current ??
      (document.activeElement instanceof HTMLElement ? document.activeElement : null);

    const id = Symbol("popover");
    pushLayer({
      id,
      kind: "popover",
      isDisabled: () => false,
      onEscape: () => {
        const target = returnFocusRefRef.current?.current ?? triggerEl;
        if (target && target.isConnected && target !== document.body) {
          target.focus({ preventScroll: true });
        }
        onCloseRef.current();
      },
    });

    const onPointerDown = (e: PointerEvent) => {
      if (!isInsideRef.current(e.target)) {
        onCloseRef.current();
      }
    };

    const onFocusIn = (e: FocusEvent) => {
      if (!isInsideRef.current(e.target)) {
        onCloseRef.current();
      }
    };

    window.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("focusin", onFocusIn, true);
    return () => {
      removeLayer(id);
      window.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("focusin", onFocusIn, true);
    };
  }, [open]);
}

interface UseModalDismissOptions {
  /** Called to close the modal on Escape or true backdrop click. */
  onClose: () => void;
  /** Disable dismissal while a blocking operation (e.g. export/batch write) is in progress. */
  disabled?: boolean;
}

/**
 * Reliable Escape-key, focus-trapped, and two-way drag-safe backdrop dismissal
 * for modal dialogs.
 *
 * - Participates in the shared LIFO Escape stack so only the topmost dialog closes.
 * - Moves keyboard focus into the dialog on mount, traps Tab/Shift+Tab inside it,
 *   and restores focus to the triggering control on unmount.
 * - Tracks both `pointerdown` and `pointerup` directly on the backdrop so dragging
 *   in either direction (card -> backdrop or backdrop -> card) never closes the dialog.
 */
export function useModalDismiss({ onClose, disabled = false }: UseModalDismissOptions) {
  const onCloseRef = useRef(onClose);
  const disabledRef = useRef(disabled);
  const dialogRef = useRef<HTMLDivElement | null>(null);
  const pointerDownOnBackdropRef = useRef(false);
  const pointerUpOnBackdropRef = useRef(false);
  onCloseRef.current = onClose;
  disabledRef.current = disabled;

  useEffect(() => {
    const previouslyFocused =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;

    const id = Symbol("modal");
    pushLayer({
      id,
      kind: "modal",
      isDisabled: () => disabledRef.current,
      onEscape: () => onCloseRef.current(),
      getContainer: () => dialogRef.current,
    });

    // Move focus into the dialog synchronously on mount if focus isn't already inside it
    const container = dialogRef.current;
    if (container && (!document.activeElement || !container.contains(document.activeElement))) {
      const autoEl = container.querySelector<HTMLElement>("[autofocus]");
      if (autoEl && !autoEl.hasAttribute("disabled")) {
        autoEl.focus({ preventScroll: true });
      } else {
        container.focus({ preventScroll: true });
      }
    }

    return () => {
      removeLayer(id);
      const topModal = getTopModal();
      if (topModal) {
        const survivingContainer = topModal.getContainer?.();
        if (
          previouslyFocused &&
          previouslyFocused.isConnected &&
          survivingContainer?.contains(previouslyFocused)
        ) {
          previouslyFocused.focus({ preventScroll: true });
        } else if (survivingContainer && survivingContainer.isConnected) {
          survivingContainer.focus({ preventScroll: true });
        }
        return;
      }
      if (
        previouslyFocused &&
        previouslyFocused.isConnected &&
        previouslyFocused !== document.body
      ) {
        previouslyFocused.focus({ preventScroll: true });
      }
    };
  }, []);

  const backdropProps: {
    onPointerDown: (e: React.PointerEvent<HTMLDivElement>) => void;
    onPointerUp: (e: React.PointerEvent<HTMLDivElement>) => void;
    onClick: (e: React.MouseEvent<HTMLDivElement>) => void;
  } = {
    onPointerDown: (e) => {
      const onBackdrop = e.target === e.currentTarget;
      pointerDownOnBackdropRef.current = onBackdrop;
      pointerUpOnBackdropRef.current = false;
    },
    onPointerUp: (e) => {
      pointerUpOnBackdropRef.current = e.target === e.currentTarget;
    },
    onClick: (e) => {
      const startedOnBackdrop = pointerDownOnBackdropRef.current;
      const endedOnBackdrop = pointerUpOnBackdropRef.current;
      pointerDownOnBackdropRef.current = false;
      pointerUpOnBackdropRef.current = false;
      if (disabledRef.current) return;
      if (startedOnBackdrop && endedOnBackdrop && e.target === e.currentTarget) {
        onCloseRef.current();
      }
    },
  };

  return { backdropProps, dialogRef };
}
