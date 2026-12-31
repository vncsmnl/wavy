import "../styles/base.css";
import "../styles/widget.css";

import { call } from "../shared/api";
import { createStartup, SnapshotStore } from "../shared/store";
import { WidgetController } from "./state";
import { WidgetView } from "./view";

const WINDOW_WIDTH = 330;
const MAX_HEIGHT = 600;

function clampHeight(height: number): number {
  return Math.max(150, Math.min(MAX_HEIGHT, Math.ceil(height)));
}

async function boot(): Promise<void> {
  const app = document.getElementById("app");
  if (!app) return;

  const store = new SnapshotStore();
  const controller = new WidgetController(store, {
    addEntry: (entry) => call("add_entry", { entry }),
    deleteEntry: (id) => call("delete_entry", { id }),
    answerBreak: (id, response) => call("answer_break", { id, response }),
    snooze: (noticeId) => call("snooze", { noticeId }),
    pause: (duration) => call("pause", { duration }),
    openPanel: (panel) => call("open_panel", { panel }),
    startDragging: () => call("start_dragging"),
    closeWindow: () => call("close_window"),
  });

  const view = new WidgetView(app, controller);
  let lastHeight = 0;
  let lastForm = false;
  const syncHeight = (): void => {
    const rect = view.root.getBoundingClientRect();
    if (rect.height <= 0) return;
    // Windows applies its text size by zooming the page, which leaves fewer CSS pixels in the same
    // window.
    const zoom = Math.max(1, WINDOW_WIDTH / (window.innerWidth || WINDOW_WIDTH));
    const height = rect.height * zoom;
    document.body.classList.toggle("is-taller", height > MAX_HEIGHT);
    const next = clampHeight(height);
    const form = controller.ui.drawer !== "closed";
    if (next === lastHeight && form === lastForm) return;
    lastHeight = next;
    lastForm = form;
    void call("resize_widget", { height: next, form });
  };

  const renderNow = (): void => {
    const snap = store.snapshot;
    if (!snap) return;
    view.render(snap);
    requestAnimationFrame(syncHeight);
  };

  // Subscribe to faults and refresh errors before starting so early errors are visible.
  store.onFault((code) => controller.reportFault(code));
  store.onRefreshError((code) => controller.reportFault(code));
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

  const start = createStartup(store, {
    onBeforeStart: () => view.renderLoading(),
    onError: (locale, code, retry) => {
      view.renderStartupError(locale, code, retry);
      requestAnimationFrame(syncHeight);
    },
  });

  await start();
}

void boot();
