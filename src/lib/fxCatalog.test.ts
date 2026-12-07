// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from "vitest";
import {
  FX_CATALOG,
  FX_CATEGORIES,
  filterFxCatalog,
  getFxMeta,
  getFxShortLabel,
  getFxTitle,
  readRecentFxKinds,
  recordRecentFxKind,
} from "./fxCatalog";

function createMemoryStorage(): Storage {
  const store = new Map<string, string>();
  return {
    get length() {
      return store.size;
    },
    clear() {
      store.clear();
    },
    getItem(key: string) {
      return store.get(key) ?? null;
    },
    key(index: number) {
      return Array.from(store.keys())[index] ?? null;
    },
    removeItem(key: string) {
      store.delete(key);
    },
    setItem(key: string, value: string) {
      store.set(key, String(value));
    },
  };
}

describe("fxCatalog", () => {
  beforeEach(() => {
    if (
      !window.localStorage ||
      typeof window.localStorage.clear !== "function" ||
      typeof window.localStorage.setItem !== "function"
    ) {
      Object.defineProperty(window, "localStorage", {
        value: createMemoryStorage(),
        configurable: true,
        writable: true,
      });
    } else {
      window.localStorage.clear();
    }
  });

  it("contains all 56 unique EffectKinds with metadata", () => {
    expect(FX_CATALOG).toHaveLength(56);
    const kinds = new Set(FX_CATALOG.map((item) => item.kind));
    expect(kinds.size).toBe(56);

    for (const item of FX_CATALOG) {
      expect(getFxMeta(item.kind)).toEqual(item);
      expect(getFxShortLabel(item.kind)).toBe(item.shortLabel);
      expect(getFxTitle(item.kind)).toBe(item.title);
      expect(item.keywords.length).toBeGreaterThan(0);
    }

    expect(FX_CATEGORIES.map((c) => c.id)).toEqual([
      "all",
      "print",
      "optics",
      "cinema",
      "color",
      "time",
      "anim",
      "glitch",
    ]);
  });

  it("finds FX via rich synonyms", () => {
    expect(filterFxCatalog("xerox", "all").items[0]?.kind).toBe("copyscan");
    expect(filterFxCatalog("kodak", "all").items[0]?.kind).toBe("film_stock");
    expect(filterFxCatalog("risograph", "all").items[0]?.kind).toBe("ink_bleed");
    expect(filterFxCatalog("kintsugi", "all").items[0]?.kind).toBe("heat_fracture");
    expect(filterFxCatalog("vhs", "all").items[0]?.kind).toBe("ntsc_vhs");
    expect(filterFxCatalog("cyanotype", "all").items[0]?.kind).toBe("darkroom_print");
    expect(filterFxCatalog("vignette", "all").items[0]?.kind).toBe("vignette");
    expect(filterFxCatalog("fisheye", "all").items[0]?.kind).toBe("lens_distortion");
    expect(filterFxCatalog("sin city", "all").items[0]?.kind).toBe("selective_color");
    expect(filterFxCatalog("oil", "all").items[0]?.kind).toBe("oil_slick");
    expect(filterFxCatalog("iridescent", "all").items[0]?.kind).toBe("oil_slick");
    expect(filterFxCatalog("lightning", "all").items[0]?.kind).toBe("lichtenberg");
    expect(filterFxCatalog("pyrography", "all").items[0]?.kind).toBe("lichtenberg");
  });

  it("requires all whitespace tokens to match (multi-token AND)", () => {
    const venetianRain = filterFxCatalog("venetian rain", "all");
    expect(venetianRain.usedAllCategoryFallback).toBe(false);
    expect(venetianRain.items.map((i) => i.kind)).toEqual(["noir_atmosphere"]);

    const motionBlur = filterFxCatalog("motion blur", "all");
    expect(motionBlur.usedAllCategoryFallback).toBe(false);
    expect(motionBlur.items.map((i) => i.kind)).toEqual(["motion_blur"]);

    const radialBlur = filterFxCatalog("radial blur", "all");
    expect(radialBlur.usedAllCategoryFallback).toBe(false);
    expect(radialBlur.items.map((i) => i.kind)).toEqual(["motion_blur"]);

    const glassWarp = filterFxCatalog("glass warp", "all");
    expect(glassWarp.items[0]?.kind).toBe("displacement");
  });

  it("filters by category and falls back across all categories when scoped query has 0 hits", () => {
    const printOnly = filterFxCatalog("", "print");
    expect(printOnly.usedAllCategoryFallback).toBe(false);
    expect(printOnly.items.length).toBeGreaterThan(0);
    expect(printOnly.items.every((i) => i.category === "print")).toBe(true);

    const directHit = filterFxCatalog("risograph", "print");
    expect(directHit.usedAllCategoryFallback).toBe(false);
    expect(directHit.items[0]?.kind).toBe("ink_bleed");

    // Searching "kintsugi" while scoped to "print" should fall back to all categories
    const fallbackHit = filterFxCatalog("kintsugi", "print");
    expect(fallbackHit.usedAllCategoryFallback).toBe(true);
    expect(fallbackHit.items[0]?.kind).toBe("heat_fracture");

    // Truly nonexistent query should return empty without claiming fallback results
    const noHit = filterFxCatalog("zzzznonexistent", "print");
    expect(noHit.items).toHaveLength(0);
    expect(noHit.usedAllCategoryFallback).toBe(false);
  });

  it("ranks prefix and exact label matches ahead of keyword-only hits", () => {
    const blurHits = filterFxCatalog("blur", "all").items.map((i) => i.kind);
    expect(blurHits[0]).toBe("blur");

    const filmHits = filterFxCatalog("film", "all").items.map((i) => i.kind);
    expect(filmHits[0]).toBe("film_stock");

    const tintHits = filterFxCatalog("tint", "all").items.map((i) => i.kind);
    expect(tintHits[0]).toBe("tint");
  });

  it("persists up to 3 valid recent FX kinds in localStorage", () => {
    expect(readRecentFxKinds()).toEqual([]);

    recordRecentFxKind("film_stock");
    recordRecentFxKind("ink_bleed");
    recordRecentFxKind("heat_fracture");
    recordRecentFxKind("blur");
    expect(readRecentFxKinds()).toEqual(["blur", "heat_fracture", "ink_bleed"]);

    // Re-selecting an existing kind moves it to front without duplicating
    recordRecentFxKind("ink_bleed");
    expect(readRecentFxKinds()).toEqual(["ink_bleed", "blur", "heat_fracture"]);

    // Invalid entries in storage are safely filtered out
    window.localStorage.setItem(
      "chromoth.recentFxKinds",
      JSON.stringify(["not_a_real_fx", "film_stock", 123, "blur"])
    );
    expect(readRecentFxKinds()).toEqual(["film_stock", "blur"]);
  });
});
