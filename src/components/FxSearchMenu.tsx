import { useEffect, useMemo, useRef, useState } from "react";
import { Search, X } from "lucide-react";
import {
  FX_CATALOG,
  FX_CATEGORIES,
  filterFxCatalog,
  getFxMeta,
  readRecentFxKinds,
  recordRecentFxKind,
  type FxCatalogItem,
  type FxCategory,
} from "../lib/fxCatalog";
import { isImeComposing } from "../lib/useDismissableLayer";
import type { EffectKind } from "../types";

export interface FxSearchMenuProps {
  onSelect: (kind: EffectKind, keepOpen: boolean) => void;
  title?: string;
}

interface MenuSection {
  key: string;
  label: string;
  items: FxCatalogItem[];
}

export function FxSearchMenu({ onSelect, title }: FxSearchMenuProps) {
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<FxCategory>("all");
  const [activeIndex, setActiveIndex] = useState(0);
  const [recentKinds, setRecentKinds] = useState<EffectKind[]>(() =>
    readRecentFxKinds()
  );

  const inputRef = useRef<HTMLInputElement | null>(null);
  const rowRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const scrollOnActiveChangeRef = useRef(false);

  useEffect(() => {
    const raf = requestAnimationFrame(() => {
      inputRef.current?.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(raf);
  }, []);

  const isUnfilteredAll = query.trim() === "" && category === "all";

  const {
    sections,
    flatItems,
    usedAllCategoryFallback,
  }: {
    sections: MenuSection[];
    flatItems: FxCatalogItem[];
    usedAllCategoryFallback: boolean;
  } = useMemo(() => {
    if (isUnfilteredAll) {
      const nextSections: MenuSection[] = [];
      if (recentKinds.length > 0) {
        const recentItems = recentKinds
          .map((k) => getFxMeta(k))
          .filter((item): item is FxCatalogItem => Boolean(item));
        if (recentItems.length > 0) {
          nextSections.push({
            key: "recent",
            label: "RECENT",
            items: recentItems,
          });
        }
      }
      for (const cat of FX_CATEGORIES) {
        if (cat.id === "all") continue;
        const catItems = FX_CATALOG.filter((item) => item.category === cat.id);
        if (catItems.length > 0) {
          nextSections.push({
            key: cat.id,
            label: cat.label,
            items: catItems,
          });
        }
      }
      return {
        sections: nextSections,
        flatItems: nextSections.flatMap((sec) => sec.items),
        usedAllCategoryFallback: false,
      };
    }

    const filtered = filterFxCatalog(query, category);
    return {
      sections:
        filtered.items.length > 0
          ? [{ key: "results", label: "", items: filtered.items }]
          : [],
      flatItems: filtered.items,
      usedAllCategoryFallback: filtered.usedAllCategoryFallback,
    };
  }, [isUnfilteredAll, recentKinds, query, category]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query, category]);

  useEffect(() => {
    if (flatItems.length === 0) {
      if (activeIndex !== 0) setActiveIndex(0);
      return;
    }
    if (activeIndex >= flatItems.length) {
      setActiveIndex(flatItems.length - 1);
    }
  }, [flatItems.length, activeIndex]);

  useEffect(() => {
    if (!scrollOnActiveChangeRef.current) return;
    scrollOnActiveChangeRef.current = false;
    const el = rowRefs.current[activeIndex];
    if (el && typeof el.scrollIntoView === "function") {
      el.scrollIntoView({ block: "nearest" });
    }
  }, [activeIndex]);

  const handleSelectItem = (item: FxCatalogItem, keepOpen: boolean) => {
    const nextRecent = recordRecentFxKind(item.kind);
    setRecentKinds(nextRecent);
    onSelect(item.kind, keepOpen);
    if (keepOpen) {
      requestAnimationFrame(() => {
        inputRef.current?.focus({ preventScroll: true });
      });
    }
  };

  const handleInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (isImeComposing(e)) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (flatItems.length === 0) return;
      scrollOnActiveChangeRef.current = true;
      setActiveIndex((prev) => (prev + 1) % flatItems.length);
      return;
    }
    if (e.key === "ArrowUp") {
      e.preventDefault();
      if (flatItems.length === 0) return;
      scrollOnActiveChangeRef.current = true;
      setActiveIndex((prev) => (prev - 1 + flatItems.length) % flatItems.length);
      return;
    }
    if (e.key === "Enter") {
      if (flatItems.length === 0) return;
      e.preventDefault();
      const idx = Math.min(activeIndex, flatItems.length - 1);
      const selected = flatItems[idx];
      if (selected) {
        handleSelectItem(selected, e.shiftKey);
      }
    }
  };

  const activeCategoryLabel =
    FX_CATEGORIES.find((c) => c.id === category)?.label ?? category.toUpperCase();

  let runningRowIdx = 0;

  return (
    <div className="pb-fx-menu">
      <div className="pb-fx-head">
        {title && <div className="pb-pop-title">{title}</div>}

        <div className="pb-fx-search-wrap">
          <Search size={12} className="pb-fx-search-icon" aria-hidden="true" />
          <input
            ref={inputRef}
            type="text"
            className="pb-fx-search-input"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleInputKeyDown}
            placeholder={`Search ${FX_CATALOG.length} FX (oil, lightning, blur)…`}
            aria-label={title ?? "Search FX modules"}
            spellCheck={false}
            autoComplete="off"
          />
          {query !== "" && (
            <button
              type="button"
              className="pb-fx-search-clear"
              aria-label="Clear FX search"
              onClick={() => {
                setQuery("");
                inputRef.current?.focus({ preventScroll: true });
              }}
            >
              <X size={11} />
            </button>
          )}
        </div>

        <div className="pb-fx-cats" role="tablist" aria-label="FX Categories">
          {FX_CATEGORIES.map((cat) => (
            <button
              key={cat.id}
              type="button"
              role="tab"
              aria-selected={category === cat.id}
              className={`pb-fx-cat-btn ${category === cat.id ? "is-on" : ""}`}
              onClick={() => {
                setCategory(cat.id);
                inputRef.current?.focus({ preventScroll: true });
              }}
            >
              {cat.label}
            </button>
          ))}
        </div>
      </div>

      <div className="pb-fx-list">
        {usedAllCategoryFallback && (
          <div className="pb-fx-fallback-note">
            No matches in {activeCategoryLabel} — showing all FX
          </div>
        )}

        {flatItems.length === 0 ? (
          <div className="pb-fx-empty">
            <span>No FX match &ldquo;{query.trim()}&rdquo;</span>
            <button
              type="button"
              className="rk-seg-btn"
              onClick={() => {
                setQuery("");
                setCategory("all");
                inputRef.current?.focus({ preventScroll: true });
              }}
            >
              Reset Search
            </button>
          </div>
        ) : (
          sections.map((section) => (
            <div key={section.key} className="pb-fx-section">
              {section.label && (
                <div className="pb-pop-section">{section.label}</div>
              )}
              {section.items.map((item) => {
                const rowIdx = runningRowIdx++;
                const isHighlighted = rowIdx === activeIndex;
                return (
                  <button
                    key={`${section.key}:${item.kind}`}
                    ref={(el) => {
                      rowRefs.current[rowIdx] = el;
                    }}
                    type="button"
                    role="menuitem"
                    className={`pb-pop-item ${isHighlighted ? "is-highlighted" : ""}`}
                    onMouseEnter={() => {
                      scrollOnActiveChangeRef.current = false;
                      setActiveIndex(rowIdx);
                    }}
                    onClick={(e) => handleSelectItem(item, e.shiftKey)}
                  >
                    <span>{item.label}</span>
                    <kbd>{item.groupBadge}</kbd>
                  </button>
                );
              })}
            </div>
          ))
        )}
      </div>

      <div className="pb-fx-foot" aria-hidden="true">
        ↑↓ select · ↵ add · ⇧↵ stack
      </div>
    </div>
  );
}
