export function renderSegmentSelection(root: HTMLElement, focusKey: string, render: () => void): void {
  const selected = `.segmented__btn.is-active[data-focus-key="${focusKey}"]`;
  const wasSelected = root.querySelector(selected) !== null;
  render();
  if (!wasSelected) root.querySelector(selected)?.setAttribute("data-arrival", "");
}
