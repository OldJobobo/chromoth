import { describe, expect, it } from "vitest";
import { decodeRawPreviewPacket } from "./tauriBridge";

function buildPacket(opts: {
  stale?: boolean;
  approx?: boolean;
  width: number;
  height: number;
  gridWidth: number;
  gridHeight: number;
  sourceId: number;
  generation: number;
  renderMs: number;
  outBytes?: Uint8Array;
  origWidth?: number;
  origHeight?: number;
  origBytes?: Uint8Array;
}): ArrayBuffer {
  const out = opts.stale ? new Uint8Array(0) : (opts.outBytes ?? new Uint8Array(opts.width * opts.height * 4));
  const orig = opts.stale ? new Uint8Array(0) : (opts.origBytes ?? new Uint8Array(0));
  const buf = new ArrayBuffer(64 + out.byteLength + orig.byteLength);
  const bytes = new Uint8Array(buf);
  const view = new DataView(buf);
  bytes.set([0x43, 0x52, 0x50, 0x52], 0); // "CRPR"
  view.setUint32(4, 1, true);
  let flags = 0;
  if (opts.stale) flags |= 1;
  if (opts.approx) flags |= 2;
  if (orig.byteLength > 0) flags |= 4;
  view.setUint32(8, flags, true);
  view.setUint32(12, opts.stale ? 0 : opts.width, true);
  view.setUint32(16, opts.stale ? 0 : opts.height, true);
  view.setUint32(20, opts.gridWidth, true);
  view.setUint32(24, opts.gridHeight, true);
  view.setUint32(28, orig.byteLength > 0 ? (opts.origWidth ?? 0) : 0, true);
  view.setUint32(32, orig.byteLength > 0 ? (opts.origHeight ?? 0) : 0, true);
  view.setUint32(36, 0, true);
  view.setBigUint64(40, BigInt(opts.sourceId), true);
  view.setBigUint64(48, BigInt(opts.generation), true);
  view.setFloat64(56, opts.renderMs, true);
  bytes.set(out, 64);
  bytes.set(orig, 64 + out.byteLength);
  return buf;
}

describe("decodeRawPreviewPacket", () => {
  it("decodes zero-copy RGBA output + optional original video frame", () => {
    const out = new Uint8Array([10, 20, 30, 255, 40, 50, 60, 255]);
    const orig = new Uint8Array([1, 2, 3, 255, 4, 5, 6, 255]);
    const buf = buildPacket({
      width: 2,
      height: 1,
      gridWidth: 2,
      gridHeight: 1,
      sourceId: 42,
      generation: 7,
      renderMs: 11.25,
      outBytes: out,
      origWidth: 2,
      origHeight: 1,
      origBytes: orig,
    });
    const decoded = decodeRawPreviewPacket(buf);
    expect(decoded.stale).toBe(false);
    expect(decoded.sourceId).toBe(42);
    expect(decoded.generation).toBe(7);
    expect(decoded.width).toBe(2);
    expect(decoded.height).toBe(1);
    expect(decoded.renderMs).toBeCloseTo(11.25, 5);
    expect(Array.from(decoded.rgba ?? [])).toEqual([10, 20, 30, 255, 40, 50, 60, 255]);
    expect(Array.from(decoded.originalRgba ?? [])).toEqual([1, 2, 3, 255, 4, 5, 6, 255]);
    expect(decoded.originalWidth).toBe(2);
    expect(decoded.originalHeight).toBe(1);
    expect(decoded.rgba?.buffer).toBe(buf);
  });

  it("handles stale frames with zero pixel payload", () => {
    const buf = buildPacket({
      stale: true,
      width: 100,
      height: 100,
      gridWidth: 0,
      gridHeight: 0,
      sourceId: 9,
      generation: 3,
      renderMs: 0,
    });
    const decoded = decodeRawPreviewPacket(buf);
    expect(decoded.stale).toBe(true);
    expect(decoded.rgba).toBeNull();
    expect(decoded.width).toBe(0);
    expect(decoded.height).toBe(0);
  });

  it("rejects bad magic or truncated payload", () => {
    const bad = new Uint8Array(64);
    expect(() => decodeRawPreviewPacket(bad)).toThrow(/bad magic/);

    const trunc = buildPacket({
      width: 4,
      height: 4,
      gridWidth: 4,
      gridHeight: 4,
      sourceId: 1,
      generation: 1,
      renderMs: 1,
    }).slice(0, 70);
    expect(() => decodeRawPreviewPacket(trunc)).toThrow(/Truncated/);
  });
});
