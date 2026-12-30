import "../styles/base.css";
import "../styles/panel.css";

import { call, on } from "../shared/api";
import type { ErrorCode, Locale, Panel, Snapshot } from "../shared/contract";
import { clear, el } from "../shared/dom";
import { renderErrorShell } from "../shared/fields";
import { errorText, t } from "../shared/i18n";
import { browserLocale, createStartup, SnapshotStore } from "../shared/store";
import { HistoryView } from "./history";
import { OnboardingView } from "./onboarding";
import { SettingsView } from "./settings";

interface PanelInstance {
  dispose(): void;
  showExternalError(code: ErrorCode): void;
  onSnapshot(snap: Snapshot): void;
}

function parsePanelHash(): Panel {
  const hash = window.location.hash.replace(/^#/, "").trim();
  if (hash === "onboarding" || hash === "history" || hash === "settings") {
    return hash;
  }
  return "settings";
}

function updateDocumentMeta(panel: Panel, locale: Locale): void {
  document.documentElement.lang = locale;
  const key =
    panel === "onboarding"
      ? "ui.app.onboardingTitle"
      : panel === "history"
        ? "ui.app.historyTitle"
        : "ui.app.settingsTitle";
  document.title = t(locale, key);
}

async function boot(): Promise<void> {
  const app = document.getElementById("app");
  if (!app) return;

  let activePanel: Panel | null = null;
  let activeRoot: HTMLDivElement | null = null;
  let activeView: PanelInstance | null = null;
  let startupFailed = false;

  const detachCurrent = (): void => {
    activeView?.dispose();
    activeRoot?.remove();
    activeView = null;
    activeRoot = null;
  };

  const handlePanel = (panel: Panel): void => {
    window.location.hash = `#${panel}`;
    if (panel !== activePanel && !startupFailed && store.snapshot !== null) {
      void mountPanel(panel);
    }
  };

  // Register wavy://panel inside store startup so failures roll back and show Retry.
  const store = new SnapshotStore({
    getSnapshot: () => call("get_snapshot"),
    subscribe: (handler) => on("wavy://changed", handler),
    subscribeFault: (handler) => on("wavy://fault", handler),
    extraSubscriptions: [() => on("wavy://panel", handlePanel)],
  });

  const mountPanel = async (panel: Panel): Promise<void> => {
    detachCurrent();
    activePanel = panel;
    updateDocumentMeta(panel, store.snapshot?.locale ?? browserLocale());

    // Each panel gets its own detached root so late IPC cannot paint over a newer panel.
    const root = el("div", { className: "panel-root" });
    app.appendChild(root);
    activeRoot = root;

    const view: PanelInstance =
      panel === "onboarding"
        ? new OnboardingView(root, store)
        : panel === "history"
          ? new HistoryView(root, store)
          : new SettingsView(root, store);
    activeView = view;

    if (panel === "onboarding") await (view as OnboardingView).mount();
    else if (panel === "history") await (view as HistoryView).mount();
    else await (view as SettingsView).mount();
  };

  const showStartupError = (locale: Locale, code: ErrorCode, retry: () => void): void => {
    updateDocumentMeta(activePanel ?? parsePanelHash(), locale);
    renderErrorShell(
      app,
      errorText(locale, code) ?? t(locale, "ui.error.internal"),
      t(locale, "ui.common.retry"),
      retry,
    );
  };

  const start = createStartup(store, {
    onBeforeStart: () => {
      startupFailed = false;
    },
    onReady: async () => {
      clear(app);
      await mountPanel(parsePanelHash());
    },
    onError: (locale, code, retry) => {
      startupFailed = true;
      detachCurrent();
      showStartupError(locale, code, retry);
    },
  });

  const reportError = (code: ErrorCode): void => {
    if (code === "cancelled") return;
    if (startupFailed || !store.snapshot) {
      showStartupError(browserLocale(), code, () => void start());
      return;
    }
    activeView?.showExternalError(code);
  };

  store.onFault(reportError);
  store.onRefreshError(reportError);
  store.subscribe((snap) => {
    updateDocumentMeta(activePanel ?? parsePanelHash(), snap.locale);
    activeView?.onSnapshot(snap);
  });

  window.addEventListener("hashchange", () => {
    const next = parsePanelHash();
    if (next !== activePanel && !startupFailed && store.snapshot !== null) {
      void mountPanel(next);
    }
  });

  await start();
}

void boot();
