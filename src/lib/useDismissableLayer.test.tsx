// @vitest-environment happy-dom
import { act, useRef, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useDismissablePopover, useModalDismiss } from "./useDismissableLayer";
import { SignalChainBar } from "../components/SignalChainBar";
import type { PipelineConfig } from "../types";

(globalThis as unknown as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => {
    root.unmount();
  });
  container.remove();
});

function StackedModalsFixture() {
  const [firstOpen, setFirstOpen] = useState(false);
  const [secondOpen, setSecondOpen] = useState(false);

  return (
    <div>
      <button type="button" data-testid="open-first" onClick={() => setFirstOpen(true)}>
        Open First
      </button>
      {firstOpen && (
        <ModalCard
          testId="modal-1"
          onClose={() => setFirstOpen(false)}
          extra={
            <button type="button" data-testid="open-second" onClick={() => setSecondOpen(true)}>
              Open Second
            </button>
          }
        />
      )}
      {secondOpen && <ModalCard testId="modal-2" onClose={() => setSecondOpen(false)} />}
    </div>
  );
}

function ModalCard({
  testId,
  onClose,
  disabled = false,
  extra,
}: {
  testId: string;
  onClose: () => void;
  disabled?: boolean;
  extra?: React.ReactNode;
}) {
  const { backdropProps, dialogRef } = useModalDismiss({ onClose, disabled });
  return (
    <div data-testid={`${testId}-backdrop`} {...backdropProps}>
      <div ref={dialogRef} tabIndex={-1} data-testid={`${testId}-card`} role="dialog" aria-modal="true">
        <button type="button" data-testid={`${testId}-first`}>
          First
        </button>
        {extra}
        <button type="button" data-testid={`${testId}-last`} onClick={onClose}>
          Close
        </button>
      </div>
    </div>
  );
}

function PopoverFixture() {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const btnRef = useRef<HTMLButtonElement | null>(null);

  useDismissablePopover({
    open,
    onClose: () => setOpen(false),
    isInside: (target) => Boolean(wrapRef.current && target instanceof Node && wrapRef.current.contains(target)),
    returnFocusRef: btnRef,
  });

  return (
    <div>
      <div ref={wrapRef} data-testid="pop-wrap">
        <button
          ref={btnRef}
          type="button"
          data-testid="pop-trigger"
          onClick={() => setOpen((v) => !v)}
        >
          Trigger
        </button>
        {open && (
          <div data-testid="pop-menu">
            <input data-testid="pop-search" autoFocus />
          </div>
        )}
      </div>
      <button type="button" data-testid="outside-btn">
        Outside
      </button>
    </div>
  );
}

describe("useDismissableLayer", () => {
  it("closes only the topmost modal on Escape when stacked, and restores trigger focus on final close", () => {
    act(() => {
      root.render(<StackedModalsFixture />);
    });

    const openFirst = container.querySelector('[data-testid="open-first"]') as HTMLButtonElement;
    openFirst.focus();
    act(() => {
      openFirst.click();
    });
    expect(container.querySelector('[data-testid="modal-1-card"]')).not.toBeNull();
    // Focus moved inside modal 1 rather than staying on toolbar trigger
    expect(
      container.querySelector('[data-testid="modal-1-card"]')?.contains(document.activeElement)
    ).toBe(true);

    const openSecond = container.querySelector('[data-testid="open-second"]') as HTMLButtonElement;
    act(() => {
      openSecond.click();
    });
    expect(container.querySelector('[data-testid="modal-2-card"]')).not.toBeNull();

    // First Escape closes ONLY modal 2 AND restores focus inside surviving modal 1 (not body!)
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    expect(container.querySelector('[data-testid="modal-2-card"]')).toBeNull();
    const modal1 = container.querySelector('[data-testid="modal-1-card"]');
    expect(modal1).not.toBeNull();
    expect(modal1?.contains(document.activeElement)).toBe(true);

    // Second Escape closes modal 1 and restores focus to trigger
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    expect(container.querySelector('[data-testid="modal-1-card"]')).toBeNull();
    expect(document.activeElement).toBe(openFirst);
  });

  it("restores focus to the surviving FILE trigger when a modal launched from SignalChainBar closes via Escape", () => {
    const dummyConfig: PipelineConfig = {
      version: 2,
      mode: "dither",
      preAdjust: { brightness: 0, contrast: 0, gamma: 1, saturation: 0, invert: false },
      algorithm: {
        id: "atkinson",
        scale: 1,
        cellSize: 4,
        angle: 45,
        threshold: 0,
        diffusionStrength: 1,
        patternSpread: 0.85,
        glitchAmount: 0.5,
        glitchFrequency: 2,
        serpentine: true,
      },
      ascii: {
        charsetId: "classic_standard",
        customChars: "",
        cellSize: 10,
        charOffset: 0,
        depth: 10,
        bgColor: [10, 11, 14],
        singleColor: null,
        neoGlow: { enabled: false, color: [120, 255, 130], direction: 90, speed: 1, length: 0.25, brightness: 1.5, baseVisibility: 0.35 },
      },
      shapeShifter: { cellSize: 12, distribution: "grid", jitter: 0.35, warpAmount: 0.35, warpFrequency: 2, lumaScale: false, edgeRotate: false, bgColor: [10, 11, 14], bands: [], customShapes: [] },
      riso: { paperStock: "warm_cream", customPaper: null, separation: "auto_spot", cellSize: 5, overprint: 0.88, paperGrain: 0.35, misregDrift: 0, stepFrames: 2, syncPalette: true, drums: [] },
      plotter: { algorithm: "line_raster", spacing: 7, minStroke: 0.6, maxStroke: 3.4, angle: 0, curvature: 0.45, threshold: 0.08, iterations: 4, drawProgress: 1, inkColor: [22, 22, 26], bgColor: [246, 242, 232], useSourceColor: false, invertTone: false },
      color: { paletteId: "acid_thermal", customColors: null, depth: 5, mode: "nearest_oklab", rampBehavior: "interpolate", reverseRamp: false, preserveAlpha: true },
      effectStack: [],
      compositor: { blend: "normal", opacity: 1, mask: "none", maskThreshold: 0.45, maskSoftness: 0.18, invertMask: false },
      generator: { enabled: false, kind: "kinetic_type", layout: "wave", text: "CHROMOTH", subtext: "", scale: 1, distortion: 0.45, angle: 12, speed: 1, seed: 42, colorA: [244, 244, 240], colorB: [208, 255, 68], bgColor: [0, 0, 0] },
      temporal: { enabled: false, pattern: "blue_noise_shift", amount: 0.25, speed: 1, seed: 42 },
      timeline: { fps: 24, totalFrames: 48, trimStart: 0, trimEnd: 47, loopMode: "normal", loopBlendFrames: 16, tracks: [], modulators: [] },
    };

    function ProductionMenuToModalFixture() {
      const [modalOpen, setModalOpen] = useState(false);
      return (
        <div>
          <SignalChainBar
            source={null}
            config={dummyConfig}
            algorithms={[]}
            palettes={[]}
            activeModule="engine"
            agentAction={null}
            controlSocket="/tmp/test.sock"
            busyAction={null}
            lastAnimExport={null}
            animExportProgress={null}
            onFocusModule={() => {}}
            onToggleGenerator={() => {}}
            onToggleEffectEnabled={() => {}}
            onAddEffect={() => {}}
            onOpenFile={() => {}}
            onOpenVideo={() => {}}
            onOpenProject={() => {}}
            onSaveProject={() => {}}
            onOpenBatch={() => setModalOpen(true)}
            onPasteClipboard={() => {}}
            onCopyClipboard={() => {}}
            onLoadSample={() => {}}
            onNewGeneratorCanvas={() => {}}
            onOpenPresets={() => {}}
            onOpenExport={() => {}}
            onQuickExportPng={() => {}}
            onQuickExportSvg={() => {}}
            onExportAsciiTxt={() => {}}
            onOpenAnimExport={() => {}}
            onQuickReExportAnim={() => {}}
            onCopyAgentInfo={() => {}}
          />
          {modalOpen && <ModalCard testId="batch" onClose={() => setModalOpen(false)} />}
        </div>
      );
    }

    act(() => {
      root.render(<ProductionMenuToModalFixture />);
    });
    const fileBtn = container.querySelector('[data-pb-menu="file"] > button') as HTMLButtonElement;
    expect(fileBtn).not.toBeNull();
    act(() => {
      fileBtn.focus();
      fileBtn.click();
    });
    const batchItem = Array.from(container.querySelectorAll('[data-pb-menu="file"] .pb-pop-item')).find(
      (b) => b.textContent?.includes("Batch Process")
    ) as HTMLButtonElement;
    expect(batchItem).toBeDefined();
    act(() => {
      batchItem.focus();
      batchItem.click();
    });
    expect(container.querySelector('[data-testid="batch-card"]')).not.toBeNull();

    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    expect(container.querySelector('[data-testid="batch-card"]')).toBeNull();
    expect(document.activeElement).toBe(fileBtn);
  });

  it("ignores Escape when IME composition is active", () => {
    const onClose = vi.fn();
    act(() => {
      root.render(<ModalCard testId="ime" onClose={onClose} />);
    });

    const ev = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    Object.defineProperty(ev, "isComposing", { value: true });
    act(() => {
      window.dispatchEvent(ev);
    });
    expect(onClose).not.toHaveBeenCalled();
  });

  it("traps Tab and Shift+Tab inside the active modal", () => {
    act(() => {
      root.render(<ModalCard testId="trap" onClose={() => {}} />);
    });
    const first = container.querySelector('[data-testid="trap-first"]') as HTMLButtonElement;
    const last = container.querySelector('[data-testid="trap-last"]') as HTMLButtonElement;

    last.focus();
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true }));
    });
    expect(document.activeElement).toBe(first);

    act(() => {
      window.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Tab", shiftKey: true, bubbles: true, cancelable: true })
      );
    });
    expect(document.activeElement).toBe(last);
  });

  it("protects backdrop dismissal against drags in both directions", () => {
    const onClose = vi.fn();
    act(() => {
      root.render(<ModalCard testId="drag" onClose={onClose} />);
    });
    const backdrop = container.querySelector('[data-testid="drag-backdrop"]') as HTMLDivElement;
    const card = container.querySelector('[data-testid="drag-card"]') as HTMLDivElement;

    // Direction 1: pointerdown inside card -> pointerup on backdrop -> click on backdrop
    act(() => {
      card.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
      backdrop.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
      backdrop.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    });
    expect(onClose).not.toHaveBeenCalled();

    // Direction 2: pointerdown on backdrop -> pointerup inside card -> click on backdrop (common ancestor)
    act(() => {
      backdrop.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
      card.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
      backdrop.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    });
    expect(onClose).not.toHaveBeenCalled();

    // True backdrop click: pointerdown & pointerup both directly on backdrop
    act(() => {
      backdrop.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
      backdrop.dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
      backdrop.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("restores trigger focus on Escape from a popover search input and closes when focus leaves", () => {
    act(() => {
      root.render(<PopoverFixture />);
    });
    const trigger = container.querySelector('[data-testid="pop-trigger"]') as HTMLButtonElement;
    const outside = container.querySelector('[data-testid="outside-btn"]') as HTMLButtonElement;

    trigger.focus();
    act(() => {
      trigger.click();
    });
    const search = container.querySelector('[data-testid="pop-search"]') as HTMLInputElement;
    expect(search).not.toBeNull();
    search.focus();
    expect(document.activeElement).toBe(search);

    // Escape closes popover and restores focus back to trigger (not body!)
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    expect(container.querySelector('[data-testid="pop-menu"]')).toBeNull();
    expect(document.activeElement).toBe(trigger);

    // Re-open, then move keyboard focus to an outside button -> popover closes automatically
    act(() => {
      trigger.click();
    });
    expect(container.querySelector('[data-testid="pop-menu"]')).not.toBeNull();
    act(() => {
      outside.focus();
    });
    expect(container.querySelector('[data-testid="pop-menu"]')).toBeNull();
  });
});
