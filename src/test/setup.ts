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
