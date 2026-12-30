import "../styles/base.css";
import "../styles/panel.css";

import { on } from "../shared/api";
import type { Locale, Panel } from "../shared/contract";
import { t } from "../shared/i18n";
import { SnapshotStore } from "../shared/store";
import { HistoryView } from "./history";
import { OnboardingView } from "./onboarding";
import { SettingsView } from "./settings";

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

  const store = new SnapshotStore();
  let activePanel: Panel | null = null;
  let onboarding: OnboardingView | null = null;
  let history: HistoryView | null = null;
  let settings: SettingsView | null = null;

  const mountPanel = async (panel: Panel): Promise<void> => {
    activePanel = panel;
    const locale = store.snapshot?.locale ?? "pt-BR";
    updateDocumentMeta(panel, locale);
    onboarding = null;
    history = null;
    settings = null;

    if (panel === "onboarding") {
      onboarding = new OnboardingView(app, store);
      await onboarding.mount();
    } else if (panel === "history") {
      history = new HistoryView(app, store);
      await history.mount();
    } else {
      settings = new SettingsView(app, store);
      await settings.mount();
    }
  };

  store.subscribe((snap) => {
    const panel = activePanel ?? parsePanelHash();
    updateDocumentMeta(panel, snap.locale);
    if (onboarding) onboarding.updateLocale(snap.locale);
    if (history) history.onSnapshot();
    if (settings && !document.activeElement?.matches("input, select")) {
      settings.render();
    }
  });

  await on("wavy://panel", (panel) => {
    window.location.hash = `#${panel}`;
    if (panel !== activePanel) {
      void mountPanel(panel);
    }
  });

  window.addEventListener("hashchange", () => {
    const next = parsePanelHash();
    if (next !== activePanel) {
      void mountPanel(next);
    }
  });

  await store.start();
  await mountPanel(parsePanelHash());
}

void boot();
