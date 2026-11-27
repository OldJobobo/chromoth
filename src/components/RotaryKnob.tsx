import { useEffect, useRef, useState } from "react";

export interface RotaryKnobProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  defaultValue?: number;
  display?: string;
  accent?: "acid" | "coral";
  size?: number;
  onChange: (value: number) => void;
}

export function clampKnobValue(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

export function snapKnobStep(
  v: number,
  min: number,
  max: number,
  step: number
): number {
  const safeStep = step > 0 ? step : 0.01;
  const stepped = Math.round((v - min) / safeStep) * safeStep + min;
  const clamped = clampKnobValue(stepped, min, max);
  const decimals =
    safeStep < 1 ? Math.min(4, String(safeStep).split(".")[1]?.length ?? 2) : 0;
  return Number(clamped.toFixed(decimals));
}

export function applyKnobDragDelta(
  rawVal: number,
  dx: number,
  dy: number,
  min: number,
  max: number,
  fine: boolean
): number {
  const range = Math.max(1e-6, max - min);
  // Upward vertical drag (+dy) or slight rightward drag (+dx) increases value
  const deltaPx = dy + dx * 0.35;
  const sensitivity = fine ? 600 : 160;
  return clampKnobValue(rawVal + (deltaPx / sensitivity) * range, min, max);
}

interface DragState {
  pointerId: number;
  lastX: number;
  lastY: number;
  totalMovePx: number;
  rawVal: number;
  lastEmitted: number;
}

/**
 * Tactile hardware-inspired SVG rotary arc knob.
 * - Drag vertically (or slightly diagonally) anywhere across the window
 * - Hold Shift mid-drag for 3.75x fine precision (zero jump)
 * - Scroll wheel (Shift for single-step fine precision)
 * - Arrow keys, or double-click / Alt+click to reset
 */
export function RotaryKnob({
  label,
  value,
  min,
  max,
  step = 0.01,
  defaultValue,
  display,
  accent = "acid",
  size = 46,
  onChange,
}: RotaryKnobProps) {
  const elRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const wheelAccRef = useRef(0);
  const wheelDirRef = useRef(0);
  const suppressClickRef = useRef(false);
  const [dragging, setDragging] = useState(false);

  // Keep latest props accessible from window/native listeners without re-binding mid-drag
  const latestRef = useRef({ value, min, max, step, defaultValue, onChange });
  latestRef.current = { value, min, max, step, defaultValue, onChange };

  const safeVal = Number.isFinite(value) ? value : min;
  const range = Math.max(1e-6, max - min);
  const norm = clampKnobValue((safeVal - min) / range, 0, 1);

  // 270-degree sweep from 135deg (bottom-left) clockwise to 405deg (bottom-right)
  const r = 17;
  const circ = 2 * Math.PI * r;
  const arcLen = circ * 0.75; // 270 deg
  const fillLen = arcLen * norm;

  const angleDeg = 135 + norm * 270;
  const angleRad = (angleDeg * Math.PI) / 180;
  const nx = 23 + Math.cos(angleRad) * 12.5;
  const ny = 23 + Math.sin(angleRad) * 12.5;

  const strokeColor = accent === "coral" ? "var(--coral)" : "var(--acid)";

  // Attach native non-passive wheel listener so preventDefault reliably blocks rack scroll
  useEffect(() => {
    const el = elRef.current;
    if (!el) return;

    const onNativeWheel = (e: WheelEvent) => {
      e.preventDefault();
      e.stopPropagation();

      const { value: curVal, min: mn, max: mx, step: st, onChange: emit } =
        latestRef.current;
      const rSpan = Math.max(1e-6, mx - mn);

      // Normalize pixel vs line delta modes; scroll up => positive
      const rawDelta =
        e.deltaMode === 1
          ? -e.deltaY * 32
          : e.deltaMode === 2
          ? -e.deltaY * 120
          : -e.deltaY;
      if (Math.abs(rawDelta) < 1e-3) return;

      const dir = rawDelta > 0 ? 1 : -1;
      if (wheelDirRef.current !== dir) {
        wheelAccRef.current = 0;
        wheelDirRef.current = dir;
      }

      wheelAccRef.current += rawDelta;
      const detentPx = e.shiftKey ? 48 : 24;
      const ticks = Math.trunc(wheelAccRef.current / detentPx);
      if (ticks === 0) return;
      wheelAccRef.current -= ticks * detentPx;

      const coarseMult = e.shiftKey
        ? 1
        : Math.max(1, Math.round(rSpan / (st * 45)));
      const next = snapKnobStep(curVal + ticks * st * coarseMult, mn, mx, st);
      if (next !== curVal) {
        emit(next);
      }
    };

    el.addEventListener("wheel", onNativeWheel, { passive: false });
    return () => el.removeEventListener("wheel", onNativeWheel);
  }, []);

  const dragCleanupRef = useRef<(() => void) | null>(null);

  // Cleanup body cursor class & window listeners if component unmounts during drag
  useEffect(() => {
    return () => {
      if (dragCleanupRef.current) {
        dragCleanupRef.current();
        dragCleanupRef.current = null;
      } else if (dragRef.current) {
        dragRef.current = null;
        document.body.classList.remove("is-knob-dragging");
      }
    };
  }, []);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();

    // Alt+click resets immediately
    if (e.altKey && defaultValue !== undefined) {
      suppressClickRef.current = true;
      onChange(snapKnobStep(defaultValue, min, max, step));
      return;
    }

    const el = e.currentTarget;
    el.focus({ preventScroll: true });
    try {
      el.setPointerCapture(e.pointerId);
    } catch {
      // WebKitGTK can occasionally throw on capture; window listeners handle drag reliably.
    }

    const startVal = clampKnobValue(safeVal, min, max);
    dragRef.current = {
      pointerId: e.pointerId,
      lastX: e.clientX,
      lastY: e.clientY,
      totalMovePx: 0,
      rawVal: startVal,
      lastEmitted: startVal,
    };
    suppressClickRef.current = false;

    const endDrag = (ev?: PointerEvent) => {
      const d = dragRef.current;
      if (!d) return;
      if (ev && ev.pointerId !== d.pointerId) return;

      dragRef.current = null;
      dragCleanupRef.current = null;
      setDragging(false);
      document.body.classList.remove("is-knob-dragging");
      window.removeEventListener("pointermove", onWinMove);
      window.removeEventListener("pointerup", endDrag);
      window.removeEventListener("pointercancel", endDrag);
      window.removeEventListener("blur", onWinBlur);
      try {
        if (el.hasPointerCapture(d.pointerId)) {
          el.releasePointerCapture(d.pointerId);
        }
      } catch {
        // ignore release error
      }
    };

    const onWinMove = (ev: PointerEvent) => {
      const d = dragRef.current;
      if (!d || ev.pointerId !== d.pointerId) return;
      // Guard against missed pointerup in WebKitGTK when cursor leaves window
      if (ev.buttons === 0) {
        endDrag(ev);
        return;
      }

      const dx = ev.clientX - d.lastX;
      const dy = d.lastY - ev.clientY;
      d.lastX = ev.clientX;
      d.lastY = ev.clientY;
      d.totalMovePx += Math.hypot(dx, dy);

      // 3px deadzone keeps clicks & double-click resets snappy without flashing drag state
      if (d.totalMovePx < 3) return;
      if (!suppressClickRef.current) {
        suppressClickRef.current = true;
        setDragging(true);
        document.body.classList.add("is-knob-dragging");
      }

      const { min: mn, max: mx, step: st, onChange: emit } = latestRef.current;
      d.rawVal = applyKnobDragDelta(d.rawVal, dx, dy, mn, mx, ev.shiftKey);
      const next = snapKnobStep(d.rawVal, mn, mx, st);
      if (next !== d.lastEmitted) {
        d.lastEmitted = next;
        emit(next);
      }
    };

    const onWinBlur = () => endDrag();

    dragCleanupRef.current = () => endDrag();
    window.addEventListener("pointermove", onWinMove);
    window.addEventListener("pointerup", endDrag);
    window.addEventListener("pointercancel", endDrag);
    window.addEventListener("blur", onWinBlur);
  };

  const handleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    e.stopPropagation();
    if (suppressClickRef.current) {
      e.preventDefault();
      suppressClickRef.current = false;
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const mult = e.shiftKey ? 10 : 1;
    if (e.key === "ArrowUp" || e.key === "ArrowRight") {
      e.preventDefault();
      onChange(snapKnobStep(safeVal + step * mult, min, max, step));
    } else if (e.key === "ArrowDown" || e.key === "ArrowLeft") {
      e.preventDefault();
      onChange(snapKnobStep(safeVal - step * mult, min, max, step));
    } else if ((e.key === "Backspace" || e.key === "Delete") && defaultValue !== undefined) {
      e.preventDefault();
      onChange(snapKnobStep(defaultValue, min, max, step));
    }
  };

  const handleDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    if (defaultValue !== undefined) {
      onChange(snapKnobStep(defaultValue, min, max, step));
    }
  };

  return (
    <div
      ref={elRef}
      className={`rk-knob rk-${accent} ${dragging ? "is-dragging" : ""}`}
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={safeVal}
      title={`${label}: ${display ?? safeVal} — Drag up/down (Shift: fine), scroll, or double-click to reset`}
      onPointerDown={handlePointerDown}
      onClick={handleClick}
      onKeyDown={handleKeyDown}
      onDoubleClick={handleDoubleClick}
    >
      <svg
        width={size}
        height={size}
        viewBox="0 0 46 46"
        className="rk-svg"
        aria-hidden="true"
      >
        {/* Background track */}
        <circle
          cx="23"
          cy="23"
          r={r}
          fill="#0b0d10"
          stroke="#252a34"
          strokeWidth="3.5"
          strokeLinecap="round"
          strokeDasharray={`${arcLen} ${circ}`}
          transform="rotate(135 23 23)"
        />
        {/* Active value arc */}
        <circle
          cx="23"
          cy="23"
          r={r}
          fill="none"
          stroke={strokeColor}
          strokeWidth="3.5"
          strokeLinecap="round"
          strokeDasharray={`${Math.max(0.5, fillLen)} ${circ}`}
          transform="rotate(135 23 23)"
        />
        {/* Center cap */}
        <circle
          cx="23"
          cy="23"
          r="10.5"
          fill={dragging ? "#1c212b" : "#13161b"}
          stroke={dragging ? strokeColor : "#242934"}
          strokeWidth={dragging ? "1.4" : "1"}
        />
        {/* Pointer needle */}
        <line
          x1="23"
          y1="23"
          x2={nx}
          y2={ny}
          stroke="#eef0f4"
          strokeWidth="2"
          strokeLinecap="round"
        />
      </svg>
      <span className="rk-val">{display ?? safeVal.toFixed(step < 1 ? 2 : 0)}</span>
      <span className="rk-lbl">{label}</span>
    </div>
  );
}
