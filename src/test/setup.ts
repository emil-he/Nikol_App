import "@testing-library/jest-dom/vitest";

// jsdom has no layout. ProseMirror (TipTap) measures selections via Range
// geometry and elementFromPoint; give it empty-but-valid answers in tests.
const emptyRects = () => {
  const list = [] as unknown as DOMRectList;
  (list as unknown as { item: () => null }).item = () => null;
  return list;
};
if (typeof Range !== "undefined" && !Range.prototype.getClientRects) {
  Range.prototype.getClientRects = emptyRects;
  Range.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 0, 0);
}
if (typeof document !== "undefined" && !document.elementFromPoint) {
  document.elementFromPoint = () => null;
}

// jsdom lacks matchMedia (used for reduced-motion, theme and DPR checks).
if (typeof window !== "undefined" && !window.matchMedia) {
  window.matchMedia = (query: string) =>
    ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
      dispatchEvent: () => false,
    }) as unknown as MediaQueryList;
}

// jsdom lacks element scrolling APIs.
if (typeof Element !== "undefined") {
  if (!Element.prototype.scrollTo) Element.prototype.scrollTo = function () {} as typeof Element.prototype.scrollTo;
  if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = function () {};
}
