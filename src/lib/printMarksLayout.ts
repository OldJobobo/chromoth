import type { PrintMarksConfig, RgbTriple } from "../types";

export interface PrintSheetLayout {
  trimW: number;
  trimH: number;
  bleedPx: number;
  slugPx: number;
  totalW: number;
  totalH: number;
  trimX0: number;
  trimY0: number;
  bleedX0: number;
  bleedY0: number;
  bleedW: number;
  bleedH: number;
  tonboSep: number;
  bleedMm: number;
  dpi: number;
}

export interface PrintMarksSvgGeometry {
  strokeWidth: number;
  markColor: string;
  paperColor: string;
  cropPaths: string[];
  registrationPaths: string[];
  registrationCircles: Array<{ cx: number; cy: number; r: number }>;
  trimBox: { x: number; y: number; width: number; height: number } | null;
}

function clampByte(v: number): number {
  if (!Number.isFinite(v)) return 0;
  return Math.min(255, Math.max(0, Math.round(v)));
}

function rgbToHex(rgb: RgbTriple): string {
  const r = clampByte(rgb[0]).toString(16).padStart(2, "0");
  const g = clampByte(rgb[1]).toString(16).padStart(2, "0");
  const b = clampByte(rgb[2]).toString(16).padStart(2, "0");
  return `#${r}${g}${b}`;
}

function fmtCoord(n: number): string {
  return Number(n.toFixed(2)).toString();
}

export function isPrintMarksActive(marks: PrintMarksConfig): boolean {
  return (
    marks.cropMarks !== "none" ||
    (Number.isFinite(marks.bleedMm) && marks.bleedMm > 0) ||
    Boolean(marks.showTrimBox)
  );
}

export function computePrintSheetLayout(
  trimW: number,
  trimH: number,
  marks: PrintMarksConfig
): PrintSheetLayout {
  const bleedMm = Number.isFinite(marks.bleedMm)
    ? Math.min(15, Math.max(0, marks.bleedMm))
    : 0;
  const dpi = Number.isFinite(marks.dpi)
    ? Math.min(1200, Math.max(72, marks.dpi))
    : 300;
  const pxPerMm = dpi / 25.4;
  const bleedPx = Math.min(1024, Math.round(bleedMm * pxPerMm));
  const slugPx =
    marks.cropMarks !== "none"
      ? Math.min(160, Math.max(28, Math.round(10.0 * pxPerMm)))
      : marks.showTrimBox
      ? 16
      : 0;
  const tonboSep =
    bleedPx >= 4
      ? bleedPx
      : Math.min(24, Math.max(6, Math.round(3.0 * pxPerMm)));

  const tw = Math.max(1, Math.round(trimW));
  const th = Math.max(1, Math.round(trimH));
  const totalW = tw + 2 * (bleedPx + slugPx);
  const totalH = th + 2 * (bleedPx + slugPx);
  const bleedX0 = slugPx;
  const bleedY0 = slugPx;
  const bleedW = tw + 2 * bleedPx;
  const bleedH = th + 2 * bleedPx;
  const trimX0 = slugPx + bleedPx;
  const trimY0 = slugPx + bleedPx;

  return {
    trimW: tw,
    trimH: th,
    bleedPx,
    slugPx,
    totalW,
    totalH,
    trimX0,
    trimY0,
    bleedX0,
    bleedY0,
    bleedW,
    bleedH,
    tonboSep,
    bleedMm,
    dpi,
  };
}

export function buildPrintMarksSvgGeometry(
  layout: PrintSheetLayout,
  marks: PrintMarksConfig
): PrintMarksSvgGeometry {
  const paperRgb: RgbTriple = marks.paperColor ?? [255, 255, 255];
  const paperColor = rgbToHex(paperRgb);
  const lum =
    (0.2126 * paperRgb[0] + 0.7152 * paperRgb[1] + 0.0722 * paperRgb[2]) /
    255.0;
  const markColor = lum < 0.25 ? "#EEEEF2" : "#121216";
  const strokeWidth = Math.min(2.5, Math.max(0.75, layout.dpi / 300.0));
  const gap = Math.min(14, Math.max(4, layout.slugPx * 0.2));
  const marginEdge = 3;

  const tx0 = layout.trimX0;
  const ty0 = layout.trimY0;
  const tx1 = layout.trimX0 + layout.trimW;
  const ty1 = layout.trimY0 + layout.trimH;
  const bx0 = layout.bleedX0;
  const by0 = layout.bleedY0;
  const bx1 = layout.bleedX0 + layout.bleedW;
  const by1 = layout.bleedY0 + layout.bleedH;

  const lx0 = marginEdge;
  const lx1 = Math.max(lx0 + 2, bx0 - gap);
  const rx0 = Math.min(layout.totalW - marginEdge - 2, bx1 + gap);
  const rx1 = layout.totalW - marginEdge;
  const top0 = marginEdge;
  const top1 = Math.max(top0 + 2, by0 - gap);
  const bot0 = Math.min(layout.totalH - marginEdge - 2, by1 + gap);
  const bot1 = layout.totalH - marginEdge;

  const cropPaths: string[] = [];
  const registrationPaths: string[] = [];
  const registrationCircles: Array<{ cx: number; cy: number; r: number }> = [];

  if (marks.cropMarks === "standard") {
    cropPaths.push(
      `M${fmtCoord(tx0)} ${fmtCoord(top0)} V${fmtCoord(top1)} ` +
        `M${fmtCoord(lx0)} ${fmtCoord(ty0)} H${fmtCoord(lx1)} ` +
        `M${fmtCoord(tx1)} ${fmtCoord(top0)} V${fmtCoord(top1)} ` +
        `M${fmtCoord(rx0)} ${fmtCoord(ty0)} H${fmtCoord(rx1)} ` +
        `M${fmtCoord(tx0)} ${fmtCoord(bot0)} V${fmtCoord(bot1)} ` +
        `M${fmtCoord(lx0)} ${fmtCoord(ty1)} H${fmtCoord(lx1)} ` +
        `M${fmtCoord(tx1)} ${fmtCoord(bot0)} V${fmtCoord(bot1)} ` +
        `M${fmtCoord(rx0)} ${fmtCoord(ty1)} H${fmtCoord(rx1)}`
    );

    if (marks.registrationMarks) {
      const cx = tx0 + layout.trimW * 0.5;
      const cy = ty0 + layout.trimH * 0.5;
      const regR = Math.min(14, Math.max(5, layout.slugPx * 0.22));
      const cross = regR * 1.5;
      const topCy = layout.slugPx * 0.5;
      const botCy = layout.totalH - layout.slugPx * 0.5;
      const leftCx = layout.slugPx * 0.5;
      const rightCx = layout.totalW - layout.slugPx * 0.5;

      const targets: Array<[number, number]> = [
        [cx, topCy],
        [cx, botCy],
        [leftCx, cy],
        [rightCx, cy],
      ];
      for (const [rcx, rcy] of targets) {
        registrationCircles.push({ cx: rcx, cy: rcy, r: regR });
        registrationPaths.push(
          `M${(rcx - cross).toFixed(1)} ${rcy.toFixed(1)} H${(rcx + cross).toFixed(1)} ` +
            `M${rcx.toFixed(1)} ${(rcy - cross).toFixed(1)} V${(rcy + cross).toFixed(1)}`
        );
      }
    }
  } else if (marks.cropMarks === "japanese_tonbo") {
    const sep = layout.tonboSep;
    const ox0 = tx0 - sep;
    const oy0 = ty0 - sep;
    const ox1 = tx1 + sep;
    const oy1 = ty1 + sep;

    const stepExt = Math.max(3, gap * 0.5);
    const lxBleedEnd = Math.min(bx0 - 1, lx1 + stepExt);
    const rxBleedStart = Math.max(bx1 + 1, rx0 - stepExt);
    const topBleedEnd = Math.min(by0 - 1, top1 + stepExt);
    const botBleedStart = Math.max(by1 + 1, bot0 - stepExt);

    cropPaths.push(
      `M${fmtCoord(lx0)} ${fmtCoord(ty0)} H${fmtCoord(lx1)} M${fmtCoord(lx0)} ${fmtCoord(oy0)} H${fmtCoord(lxBleedEnd)} M${fmtCoord(tx0)} ${fmtCoord(top0)} V${fmtCoord(top1)} M${fmtCoord(ox0)} ${fmtCoord(top0)} V${fmtCoord(topBleedEnd)}`,
      `M${fmtCoord(rx0)} ${fmtCoord(ty0)} H${fmtCoord(rx1)} M${fmtCoord(rxBleedStart)} ${fmtCoord(oy0)} H${fmtCoord(rx1)} M${fmtCoord(tx1)} ${fmtCoord(top0)} V${fmtCoord(top1)} M${fmtCoord(ox1)} ${fmtCoord(top0)} V${fmtCoord(topBleedEnd)}`,
      `M${fmtCoord(lx0)} ${fmtCoord(ty1)} H${fmtCoord(lx1)} M${fmtCoord(lx0)} ${fmtCoord(oy1)} H${fmtCoord(lxBleedEnd)} M${fmtCoord(tx0)} ${fmtCoord(bot0)} V${fmtCoord(bot1)} M${fmtCoord(ox0)} ${fmtCoord(botBleedStart)} V${fmtCoord(bot1)}`,
      `M${fmtCoord(rx0)} ${fmtCoord(ty1)} H${fmtCoord(rx1)} M${fmtCoord(rxBleedStart)} ${fmtCoord(oy1)} H${fmtCoord(rx1)} M${fmtCoord(tx1)} ${fmtCoord(bot0)} V${fmtCoord(bot1)} M${fmtCoord(ox1)} ${fmtCoord(botBleedStart)} V${fmtCoord(bot1)}`
    );

    if (marks.registrationMarks) {
      const cx = tx0 + layout.trimW * 0.5;
      const cy = ty0 + layout.trimH * 0.5;
      const halfBar = Math.min(32, Math.max(10, layout.slugPx * 0.45));
      const topBarY = (top0 + top1) * 0.5;
      const botBarY = (bot0 + bot1) * 0.5;
      const leftBarX = (lx0 + lx1) * 0.5;
      const rightBarX = (rx0 + rx1) * 0.5;

      registrationPaths.push(
        `M${(cx - halfBar).toFixed(1)} ${topBarY.toFixed(1)} H${(cx + halfBar).toFixed(1)} M${cx.toFixed(1)} ${top0.toFixed(1)} V${top1.toFixed(1)}`,
        `M${(cx - halfBar).toFixed(1)} ${botBarY.toFixed(1)} H${(cx + halfBar).toFixed(1)} M${cx.toFixed(1)} ${bot0.toFixed(1)} V${bot1.toFixed(1)}`,
        `M${leftBarX.toFixed(1)} ${(cy - halfBar).toFixed(1)} V${(cy + halfBar).toFixed(1)} M${lx0.toFixed(1)} ${cy.toFixed(1)} H${lx1.toFixed(1)}`,
        `M${rightBarX.toFixed(1)} ${(cy - halfBar).toFixed(1)} V${(cy + halfBar).toFixed(1)} M${rx0.toFixed(1)} ${cy.toFixed(1)} H${rx1.toFixed(1)}`
      );
    }
  }

  const trimBox = marks.showTrimBox
    ? { x: tx0, y: ty0, width: layout.trimW, height: layout.trimH }
    : null;

  return {
    strokeWidth,
    markColor,
    paperColor,
    cropPaths,
    registrationPaths,
    registrationCircles,
    trimBox,
  };
}
