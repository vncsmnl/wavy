import "../styles/base.css";
import "../styles/widget.css";

import { call } from "../shared/api";
import { SnapshotStore } from "../shared/store";
import { WidgetController } from "./state";
import { WidgetView } from "./view";

function clampHeight(height: number): number {
  return Math.max(150, Math.min(600, Math.ceil(height)));
}

async function boot(): Promise<void> {
  const app = document.getElementById("app");
  if (!app) return;

  const store = new SnapshotStore();
  const controller = new WidgetController(store, {
    addEntry: (entry) => call("add_entry", { entry }),
    deleteEntry: (id) => call("delete_entry", { id }),
    snooze: (noticeId) => call("snooze", { noticeId }),
    pause: (duration) => call("pause", { duration }),
    openPanel: (panel) => call("open_panel", { panel }),
    closeWindow: () => call("close_window"),
  });

  const view = new WidgetView(app, controller);
  view.renderLoading();

  let lastHeight = 0;
  const syncHeight = (): void => {
    const rect = view.root.getBoundingClientRect();
    if (rect.height <= 0) return;
    const next = clampHeight(rect.height);
    if (next === lastHeight) return;
    lastHeight = next;
    void call("resize_widget", { height: next });
  };

  const renderNow = (): void => {
    const snap = store.snapshot;
    if (!snap) return;
    view.render(snap);
    requestAnimationFrame(syncHeight);
  };

  store.subscribe(renderNow);
  controller.subscribe(renderNow);

  if (typeof ResizeObserver !== "undefined") {
    const observer = new ResizeObserver(syncHeight);
    observer.observe(view.root);
  }

  window.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      ev.preventDefault();
      void controller.handleEscape();
    }
  });

  await store.start();
}

void boot();
