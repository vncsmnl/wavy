import { pauseEditor } from "../shared/pause";
import type { ErrorCode, Locale, PauseFor, Snapshot } from "../shared/contract";
import {
  announce,
  captureFocus,
  clear,
  createSegmented,
  el,
  restoreFocus,
} from "../shared/dom";
import { createUnitField } from "../shared/fields";
import { createIcon, type IconName } from "../shared/icons";
import { errorText, formatNumber, formatWhen, msg, t, tWhen } from "../shared/i18n";
import { Swell } from "./swell";
import { Tone } from "./tone";
import { secondaryVolumes, type DrawerMode, type WidgetController } from "./state";

const SVG_NS = "http://www.w3.org/2000/svg";

// Seamless 330px-periodic double-width paths so translateX(-330px) loops without seam.
const BACK_WAVE_PATH =
  "M0 10C27.5 2 55 2 82.5 10C110 18 137.5 18 165 10C192.5 2 220 2 247.5 10C275 18 302.5 18 330 10C357.5 2 385 2 412.5 10C440 18 467.5 18 495 10C522.5 2 550 2 577.5 10C605 18 632.5 18 660 10V24H0Z";
const FRONT_WAVE_PATH =
  "M0 12C55 20 110 20 165 12C220 4 275 4 330 12C385 20 440 20 495 12C550 4 605 4 660 12V24H0Z";

function createWaveSvg(className: string, pathData: string): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 660 22");
  svg.setAttribute("width", "660");
  svg.setAttribute("height", "22");
  svg.setAttribute("preserveAspectRatio", "none");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  svg.classList.add("water__wave", className);

  const path = document.createElementNS(SVG_NS, "path");
  path.setAttribute("d", pathData);
  path.setAttribute("fill", "currentColor");
  svg.appendChild(path);
  return svg;
}

export class WidgetView {
  readonly root: HTMLElement;
  private readonly waterEl: HTMLDivElement;
  private readonly waterLevelEl: HTMLDivElement;
  private readonly contentEl: HTMLDivElement;
  private readonly progressEl: HTMLDivElement;
  private readonly drawerEl: HTMLDivElement;
  private readonly controller: WidgetController;
  private readonly announcedBreakIds = new Set<string>();
  private eyesTimer: {
    id: string;
    deadline: number;
    interval: ReturnType<typeof setInterval>;
    tone: Tone | null;
  } | null = null;
  private lastAnnouncedKey = "";
  private customAmountDraft = "300";
  private customValidationError: string | null = null;
  private lastDrawer: DrawerMode = "closed";
  private lastCustomKey = "";
  private lastSnapshot: Snapshot | null = null;
  private pendingGoalArrival = false;
  private lastLogId: string | undefined;
  private displayedMl = 0;
  private countFrame = 0;
  private splash: HTMLElement | undefined;
  private waterMotion: Animation | undefined;
  private readonly swell: Swell;

  constructor(container: HTMLElement, controller: WidgetController) {
    this.controller = controller;
    this.waterLevelEl = el("div", { className: "water-level" }, [
      createWaveSvg("water__wave--back", BACK_WAVE_PATH),
      createWaveSvg("water__wave--front", FRONT_WAVE_PATH),
      el("div", { className: "water__body" }),
    ]);

    this.swell = new Swell(this.waterLevelEl);

    this.waterEl = el(
      "div",
      { className: "water", attrs: { "aria-hidden": "true" } },
      [this.waterLevelEl],
    );

    this.progressEl = el("div", { className: "sr-only" });
    this.contentEl = el("div", { className: "widget-content" });
    this.drawerEl = el("div", { className: "widget-drawer", attrs: { hidden: true } });

    const face = el("div", { className: "widget-face" }, [
      this.waterEl,
      this.progressEl,
      this.contentEl,
    ]);
    face.addEventListener("mousedown", (ev) => {
      if (ev.button !== 0 || ev.detail !== 1) return;
      if (ev.target instanceof Element && ev.target.closest(
        'button, a, input, select, textarea, label, summary, [contenteditable]:not([contenteditable="false"]), ' +
        '[tabindex]:not([tabindex="-1"]), [role="button"], [role="link"], [role="menuitem"], ' +
        '[role="tab"], [role="checkbox"], [role="radio"], [role="switch"], [role="option"]',
      )) return;
      ev.preventDefault();
      void this.controller.startDragging();
    });
    this.root = el("main", { className: "widget-tile" }, [face, this.drawerEl]);

    this.root.addEventListener("click", (ev) => {
      if (ev.target instanceof Element && ev.target.closest('button[aria-disabled="true"]')) {
        ev.preventDefault();
        ev.stopPropagation();
      }
    }, true);

    clear(container);
    container.appendChild(this.root);
  }

  renderLoading(): void {
    this.stopEyesTimer();
    cancelAnimationFrame(this.countFrame);
    this.splash?.remove();
    this.lastSnapshot = null;
    this.pendingGoalArrival = false;
    this.lastDrawer = "closed";
    delete this.drawerEl.dataset.entrance;
    this.waterMotion?.cancel();
    this.swell.cancel();
    this.waterEl.hidden = true;
    this.drawerEl.hidden = true;
    clear(this.contentEl);
    this.contentEl.appendChild(
      el("p", { className: "widget-empty-loading", text: t("en", "ui.widget.loading") }),
    );
  }

  renderStartupError(locale: Locale, code: ErrorCode, onRetry: () => void): void {
    this.stopEyesTimer();
    document.documentElement.lang = locale;
    cancelAnimationFrame(this.countFrame);
    this.splash?.remove();
    this.lastSnapshot = null;
    this.pendingGoalArrival = false;
    this.lastDrawer = "closed";
    delete this.drawerEl.dataset.entrance;
    this.waterMotion?.cancel();
    this.swell.cancel();
    this.waterEl.hidden = true;
    this.drawerEl.hidden = true;
    const message = errorText(locale, code) ?? t(locale, "ui.error.internal");
    clear(this.contentEl);
    this.contentEl.append(
      el("div", { className: "widget-top" }, [
        this.buildStatus(
          "warn",
          t(locale, "ui.widget.errorStatus"),
          "widget-status widget-status--error",
          t(locale, "ui.widget.errorStatus"),
        ),
      ]),
      el("div", { className: "widget-spacer" }),
      el("div", { className: "widget-bottom" }, [
        el("p", { className: "widget-msg", text: message, attrs: { role: "alert" } }),
        el("div", { className: "widget-actions" }, [
          el("button", {
            className: "btn btn--primary",
            text: t(locale, "ui.common.retry"),
            attrs: { type: "button" },
            on: { click: onRetry },
          }),
        ]),
      ]),
    );
    announce(message);
  }

  render(snapshot: Snapshot): void {
    const { locale, mode, hold, pureMl, goalMl, ignored, nextMs, paused, quickMl } = snapshot;
    const { ui } = this.controller;
    const savedFocus = captureFocus(this.root);
    const prevDrawer = this.lastDrawer;
    document.documentElement.lang = locale;

    const showWater = mode === "active" && goalMl !== null && goalMl > 0;
    const ratio = showWater ? Math.min(1, Math.max(0, pureMl / goalMl)) : 0;

    const previous = this.lastSnapshot;
    const sameDay = previous?.day === snapshot.day;
    const grew = sameDay && pureMl > previous.pureMl;
    const reachedGoal = sameDay && hold === "goalMet" && previous.hold !== "goalMet";
    if (!sameDay || hold !== "goalMet") this.pendingGoalArrival = false;
    if (reachedGoal) this.pendingGoalArrival = true;
    const logId = ui.justLogged?.id;
    const logged = previous !== null && logId !== undefined && logId !== this.lastLogId;
    this.lastSnapshot = snapshot;
    this.lastLogId = logId;

    // Keep the water offscreen at zero so the first pour and an undo to zero can travel.
    const offset = ratio === 0 ? "calc(100% + 4px)"
      : ratio >= 1 ? "-24px"
      : `calc(${(1 - ratio) * 100}% - 10px)`;
    const oldOffset = this.waterLevelEl.style.getPropertyValue("--water-offset");
    const waterChanged = oldOffset !== offset || this.waterEl.hidden === showWater || reachedGoal;
    const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    const canMove = waterChanged && showWater && !this.waterEl.hidden && sameDay &&
      (pureMl !== previous.pureMl || reachedGoal) &&
      !reduced &&
      typeof this.waterLevelEl.animate === "function";
    const from = !canMove ? ""
      : this.swell.surface !== null ? new DOMMatrix().translate(0, this.swell.surface).toString()
      : getComputedStyle(this.waterLevelEl).transform;
    const oldWaterY = from && typeof DOMMatrix !== "undefined" ? new DOMMatrix(from).m42 : null;

    // Progressbar lives on a non-interactive sibling so buttons never nest inside it.
    if (showWater) {
      this.progressEl.setAttribute("role", "progressbar");
      this.progressEl.setAttribute("aria-label", t(locale, "ui.widget.progressLabel"));
      this.progressEl.setAttribute("aria-valuemin", "0");
      this.progressEl.setAttribute("aria-valuemax", String(goalMl));
      this.progressEl.setAttribute("aria-valuenow", String(Math.min(pureMl, goalMl)));
      this.progressEl.setAttribute(
        "aria-valuetext",
        t(locale, "ui.widget.progressValue", {
          pure: formatNumber(locale, pureMl),
          goal: formatNumber(locale, goalMl),
        }),
      );
    } else {
      this.progressEl.removeAttribute("role");
      this.progressEl.removeAttribute("aria-label");
      this.progressEl.removeAttribute("aria-valuemin");
      this.progressEl.removeAttribute("aria-valuemax");
      this.progressEl.removeAttribute("aria-valuenow");
      this.progressEl.removeAttribute("aria-valuetext");
    }

    const actionErrorText =
      !ui.failedEntry && ui.errorCode ? errorText(locale, ui.errorCode) : null;
    const openBreak = !ui.failedEntry && !actionErrorText && !ui.justLogged && !snapshot.openNoticeId
      ? snapshot.openBreak
      : null;
    if (this.eyesTimer && this.eyesTimer.id !== snapshot.openBreak?.id) this.stopEyesTimer();
    const match = openBreak?.messageId.match(/^break\.(eyes|posture|move|moveEyes)\.[^.]+\.(\d+)$/);
    const breakKind = match?.[1] ?? openBreak?.kind;
    const breakArrival = !!openBreak && !this.announcedBreakIds.has(openBreak.id);

    // Top-right status badge.
    let statusNode: HTMLElement | null = null;
    const scrimClass = ratio >= 0.75 ? " widget-status--scrim" : "";

    if (ui.failedEntry) {
      statusNode = this.buildStatus(
        "warn",
        t(locale, "ui.widget.notSaved"),
        `widget-status widget-status--error${scrimClass}`,
        t(locale, "ui.widget.notSaved"),
      );
    } else if (actionErrorText) {
      statusNode = this.buildStatus(
        "warn",
        t(locale, "ui.widget.errorStatus"),
        `widget-status widget-status--error${scrimClass}`,
        t(locale, "ui.widget.errorStatus"),
      );
    } else if (hold === "paused") {
      statusNode = this.buildStatus(
        "pause",
        t(locale, "ui.widget.paused"),
        `widget-status${scrimClass}`,
        t(locale, "ui.widget.paused"),
      );
    } else if (hold === "goalMet") {
      // A silent weekend may come first. A time alone means the next one is tomorrow.
      const when = nextMs === null ? "" : formatWhen(locale, nextMs, snapshot);
      statusNode = this.buildStatus(
        "check",
        when.includes(" ") ? when : t(locale, "ui.widget.tomorrow"),
        "widget-status",
        nextMs === null
          ? t(locale, "ui.widget.goalMetOnlyAria")
          : tWhen(locale, "ui.widget.goalMetAria", nextMs, snapshot),
      );
    } else if ((hold === "asleep" || hold === "dayOff") && nextMs !== null) {
      statusNode = this.buildStatus(
        "clock",
        formatWhen(locale, nextMs, snapshot),
        "widget-status",
        tWhen(locale, `ui.widget.${hold}Aria`, nextMs, snapshot),
      );
    } else if (!openBreak && snapshot.waterDueNow) {
      const label = t(locale, "ui.widget.waterDue");
      statusNode = this.buildStatus("clock", label, `widget-status${scrimClass}`, label);
    } else if (mode === "active" && nextMs !== null) {
      const isIgnored = ignored > 0;
      statusNode = this.buildStatus(
        "clock",
        formatWhen(locale, nextMs, snapshot),
        isIgnored ? `widget-status widget-status--ignored${scrimClass}` : "widget-status",
        tWhen(
          locale,
          isIgnored ? "ui.widget.ignoredStatusLabel" : "ui.widget.nextReminderAria",
          nextMs,
          snapshot,
        ),
      );
    }

    // Subtitle under main figure.
    const subText =
      mode === "active" && goalMl !== null
        ? t(locale, "ui.widget.ofGoal", { goal: formatNumber(locale, goalMl) })
        : t(locale, "ui.widget.mlToday");

    // Bottom message line.
    let messageText = msg(locale, snapshot.messageId);
    if (ui.failedEntry) {
      messageText = t(locale, "ui.widget.saveFailedMl", {
        ml: formatNumber(locale, ui.failedEntry.ml),
      });
    } else if (actionErrorText) {
      messageText = actionErrorText;
    } else if (ui.justLogged) {
      messageText = t(locale, "ui.widget.loggedMl", {
        ml: formatNumber(locale, ui.justLogged.ml),
      });
    } else if (breakKind) {
      const variant = Number(match?.[2] ?? 1) % 2 ? 1 : 2;
      messageText = msg(locale, `breakWidget.${breakKind}.${variant}`);
    } else if (hold === "paused") {
      messageText =
        paused && paused.untilMs !== null
          ? tWhen(locale, "ui.widget.pausedUntil", paused.untilMs, snapshot)
          : t(locale, "ui.widget.pausedForever");
    }

    // Live region announcements only on discrete transitions.
    if (ui.failedEntry) {
      this.announceOnce(
        `fail:${ui.errorSeq}:${ui.failedEntry.id}`,
        `${messageText} ${ui.errorCode ? errorText(locale, ui.errorCode) ?? "" : ""}`.trim(),
      );
    } else if (actionErrorText) {
      this.announceOnce(`action-err:${ui.errorSeq}`, actionErrorText);
    } else if (ui.justLogged) {
      this.announceOnce(`log:${ui.justLogged.id}`, messageText);
    } else if (ui.statusNotice === "undone") {
      this.announceOnce(`undone:${pureMl}`, t(locale, "ui.widget.undone"));
      ui.statusNotice = null;
    } else if (ui.statusNotice === "snoozed") {
      this.lastAnnouncedKey = "";
      announce(t(locale, "ui.widget.snoozed", { min: snapshot.snoozeMin }));
      ui.statusNotice = null;
    } else if (ui.statusNotice === "paused") {
      this.lastAnnouncedKey = "";
      announce(t(locale, "ui.widget.pausedStatus"));
      ui.statusNotice = null;
    } else if (ui.statusNotice === "resumed") {
      this.lastAnnouncedKey = "";
      announce(t(locale, "ui.widget.resumedStatus"));
      ui.statusNotice = null;
    }

    if (breakArrival) {
      this.announcedBreakIds.add(openBreak.id);
      announce(messageText);
    }

    // Action buttons.
    const actions: HTMLElement[] = [];
    const moreExpanded = ui.drawer !== "closed";
    const moreBtn = el(
      "button",
      {
        className: "btn-circle",
        attrs: {
          type: "button",
          "data-focus-key": "more",
          "aria-label": t(locale, moreExpanded ? "ui.widget.less" : "ui.widget.more"),
          "aria-expanded": String(moreExpanded),
          "aria-controls": "widget-drawer",
          "aria-disabled": ui.pending ? "true" : undefined,
        },
        on: { click: () => this.controller.toggleMenu() },
      },
      [createIcon(moreExpanded ? "up" : "dots", 18, moreExpanded ? 2 : 2.6)],
    );

    if (ui.failedEntry) {
      const retryBtn = el(
        "button",
        {
          className: "btn btn--on-water",
          attrs: { type: "button", "data-focus-key": "primary-action", "aria-disabled": ui.pending ? "true" : undefined },
          on: { click: () => void this.controller.retry() },
        },
        [createIcon("plus", 16, 2.2), t(locale, "ui.widget.retry")],
      );
      actions.push(moreBtn, retryBtn);
    } else if (ui.justLogged) {
      actions.push(
        moreBtn,
        el("button", {
          className: "btn btn--secondary",
          text: t(locale, "ui.widget.undo"),
          attrs: { type: "button", "data-focus-key": "primary-action", "aria-disabled": ui.pending ? "true" : undefined },
          on: { click: () => void this.controller.undo() },
        }),
      );
    } else if (openBreak) {
      actions.push(moreBtn);
      if (openBreak.canSnooze) {
        actions.push(el("button", {
          className: "btn-circle",
          attrs: {
            type: "button",
            "data-focus-key": "break-snooze",
            "aria-label": t(locale, "ui.breaks.snoozeAria", { min: snapshot.snoozeMin }),
            "aria-disabled": ui.pending ? "true" : undefined,
          },
          on: { click: () => {
            if (this.lastSnapshot?.openBreak?.id !== openBreak.id) return;
            this.stopEyesTimer();
            void this.controller.answerBreak(openBreak.id, "snoozed");
          } },
        }, [createIcon("snooze", 18, 2)]));
      }
      actions.push(el("button", {
        className: "btn btn--primary",
        text: t(locale, "ui.breaks.done"),
        attrs: {
          type: "button",
          "data-focus-key": "primary-action",
          "data-eyes-id": breakKind === "eyes" ? openBreak.id : undefined,
          "aria-label": breakKind === "eyes" ? t(locale, "ui.breaks.startTimer") : undefined,
          "aria-disabled": ui.pending ? "true" : undefined,
        },
        on: { click: (event) => {
          if (event.detail > 1) return;
          if (breakKind === "eyes") this.pressEyesButton(openBreak.id);
          else void this.controller.answerBreak(openBreak.id, "done");
        } },
      }));
    } else if (hold === "paused") {
      actions.push(
        moreBtn,
        el(
          "button",
          {
            className: "btn btn--resume",
            attrs: { type: "button", "data-focus-key": "primary-action", "aria-disabled": ui.pending ? "true" : undefined },
            on: { click: () => void this.controller.pause("off") },
          },
          [createIcon("play", 15, 2), t(locale, "ui.widget.resume")],
        ),
      );
    } else if (mode === "noGoal") {
      actions.push(
        moreBtn,
        el("button", {
          className: "btn btn--secondary",
          text: t(locale, "ui.widget.setGoal"),
          attrs: { type: "button", "data-focus-key": "primary-action", "aria-disabled": ui.pending ? "true" : undefined },
          on: { click: () => void this.controller.openPanel("settings") },
        }),
      );
    } else if (hold === "goalMet" || hold === "asleep") {
      actions.push(moreBtn);
    } else {
      const addLabel = t(locale, "ui.widget.volumeMl", { ml: formatNumber(locale, quickMl) });
      actions.push(
        moreBtn,
        el(
          "button",
          {
            className: "btn btn--on-water",
            attrs: {
              type: "button",
              "data-focus-key": "primary-action",
              "aria-label": t(locale, "ui.widget.addVolumeAria", {
                ml: formatNumber(locale, quickMl),
              }),
              "aria-disabled": ui.pending ? "true" : undefined,
            },
            on: { click: () => void this.controller.log("water", quickMl) },
          },
          [createIcon("plus", 16, 2.2), addLabel],
        ),
      );
    }

    if (!previous) {
      this.contentEl.replaceChildren(
        el("div", { className: "widget-top" }),
        el("p", { className: "widget-sub" }),
        el("div", { className: "widget-spacer" }),
        el("div", { className: "widget-bottom" }, [
          el("p", { className: "widget-msg" }),
          el("div", { className: "widget-actions" }),
        ]),
      );
    }

    const top = this.contentEl.querySelector<HTMLElement>(".widget-top")!;
    const amountText = formatNumber(locale, pureMl);
    const oldAmount = top.querySelector(".widget-amount");
    if (oldAmount?.textContent !== amountText || (sameDay && pureMl !== previous.pureMl)) {
      cancelAnimationFrame(this.countFrame);
      const amount = el("h1", {
        className: "widget-amount",
        text: amountText,
        attrs: { "aria-label": amountText },
      });
      if (oldAmount) oldAmount.replaceWith(amount);
      else top.prepend(amount);

      if (!reduced && sameDay && pureMl !== previous.pureMl) {
        let start: number | undefined;
        const initial = this.displayedMl;
        const tick = (now: number): void => {
          start ??= now;
          // Up with the wave, once the drop has landed. Down at once, for an undo.
          const t = Math.min(1, Math.max(0, grew ? (now - start - 230) / 1050 : (now - start) / 520));
          const part = grew ? t * t * (3 - 2 * t) : 1 - (1 - t) ** 3;
          this.displayedMl = Math.round(initial + (pureMl - initial) * part);
          if (t < 1) {
            amount.dataset.digits = formatNumber(document.documentElement.lang as Locale, this.displayedMl);
            this.countFrame = requestAnimationFrame(tick);
          } else {
            delete amount.dataset.digits;
          }
        };
        amount.dataset.digits = formatNumber(locale, initial);
        this.countFrame = requestAnimationFrame(tick);
      } else {
        this.displayedMl = pureMl;
      }
    }
    const oldStatus = top.querySelector<HTMLElement>(".widget-status");
    const showGoalArrival = this.pendingGoalArrival && statusNode !== null &&
      hold === "goalMet" && !ui.failedEntry && !actionErrorText;
    if (!statusNode) oldStatus?.remove();
    else if (oldStatus?.innerHTML !== statusNode.innerHTML ||
             oldStatus.className !== statusNode.className || showGoalArrival) {
      if (showGoalArrival) {
        this.pendingGoalArrival = false;
        statusNode.dataset.arrival = "";
      }
      if (oldStatus) oldStatus.replaceWith(statusNode);
      else top.append(statusNode);
    }
    this.contentEl.querySelector(".widget-sub")!.textContent = subText;
    let bottom = this.contentEl.querySelector<HTMLElement>(".widget-bottom")!;
    if (breakArrival) {
      const arriving = el("div", {
        className: "widget-bottom",
        attrs: { "data-break-arrival": "" },
      }, [...bottom.children]);
      bottom.replaceWith(arriving);
      bottom = arriving;
    } else if (!openBreak) {
      bottom.removeAttribute("data-break-arrival");
    }
    const message = bottom.querySelector<HTMLElement>(".widget-msg")!;
    if (message.textContent !== messageText || logged) {
      const line = el("p", {
        className: logged ? "widget-msg widget-msg--logged" : "widget-msg",
        text: messageText,
        attrs: actionErrorText ? { role: "alert" } : undefined,
      });
      message.replaceWith(line);
    } else if (actionErrorText) {
      message.setAttribute("role", "alert");
    } else {
      message.removeAttribute("role");
    }
    bottom.querySelector(".widget-actions")!.replaceChildren(...actions);
    this.updateEyesButton();

    if (waterChanged) {
      this.waterMotion?.cancel();
      this.waterMotion = undefined;
      const interrupted = this.swell.cancel();
      this.waterEl.hidden = !showWater;
      this.waterLevelEl.style.setProperty("--water-offset", offset);
      this.waterLevelEl.toggleAttribute("data-filled", ratio > 0);
      if (canMove) {
        const style = getComputedStyle(this.waterLevelEl);
        const to = style.transform;
        if (from !== to || reachedGoal) {
          const easeOut = style.getPropertyValue("--ease-out").trim() || "linear";
          // High contrast hides the waves and leaves a flat line.
          const flat = window.matchMedia?.("(forced-colors: active)").matches;
          if ((grew || reachedGoal) && oldWaterY !== null && !flat) {
            this.swell.rise(interrupted ?? oldWaterY, new DOMMatrix(to).m42, reachedGoal ? 30 : null);
          } else if (interrupted && !flat) {
            this.swell.fall(interrupted, new DOMMatrix(to).m42);
          } else {
            this.waterMotion = this.waterLevelEl.animate(
                [{ transform: from }, { transform: to }],
                { duration: 520, easing: easeOut },
              );
          }
        }
      }
    }
    if (!reduced && sameDay && (pureMl !== previous.pureMl || reachedGoal)) {
      this.splash?.remove();
      if (grew || reachedGoal) {
        const splash = el("div", {
          className: reachedGoal ? "pour pour--goal" : "pour",
          attrs: { "aria-hidden": "true" },
        }, [el("i"), el("b"), ...(reachedGoal ? [el("em"), el("em"), el("em"), el("em"), el("em")] : [])]);
        const height = this.waterEl.clientHeight;
        // Without a goal there is no water to land on, so the drop stops above the buttons.
        const landing = showWater
          ? Math.max(24, Math.min(height - 8, (oldWaterY ?? height) + 8))
          : 88;
        splash.style.setProperty("--landing", `${landing}px`);
        splash.style.setProperty("--surface", "30px");
        splash.lastElementChild?.addEventListener("animationend", () => splash.remove(), { once: true });
        this.splash = splash;
        if (showWater) this.waterEl.append(splash);
        else this.waterEl.after(splash);
      }
    }
    this.waterEl.classList.toggle("water--paused", hold === "paused");

    // Drawer.
    this.drawerEl.id = "widget-drawer";
    const drawerChanged = prevDrawer !== ui.drawer;
    this.lastDrawer = ui.drawer;
    if (drawerChanged) {
      delete this.drawerEl.dataset.entrance;
      if (previous && ui.drawer !== "closed") {
        // A rapid switch can reuse the same keyframes on this persistent container.
        this.drawerEl.dataset.entrance = ui.drawer === "menu" && prevDrawer !== "closed"
          ? "back"
          : "forward";
      }
    }

    const restoreActionFocus = () => {
      restoreFocus(this.root, savedFocus);
      if (savedFocus && !this.root.contains(document.activeElement)) {
        const primary = this.contentEl.querySelector<HTMLButtonElement>('[data-focus-key="primary-action"]');
        (primary ?? moreBtn).focus();
      }
    };

    if (ui.drawer === "closed") {
      this.drawerEl.hidden = true;
      clear(this.drawerEl);
      this.customValidationError = null;
      this.lastCustomKey = "";
      const loggedPreset = ui.justLogged && savedFocus?.focusKey?.startsWith("vol-");
      if (drawerChanged && prevDrawer === "menu" && !loggedPreset) {
        moreBtn.focus();
      } else {
        restoreActionFocus();
      }
      return;
    }

    this.drawerEl.hidden = false;
    const customKey = `${locale}:${ui.customKind}`;
    if (!drawerChanged && ((ui.drawer === "custom" && this.lastCustomKey === customKey) ||
        (ui.drawer === "pause" && this.lastCustomKey === locale))) {
      // Keep the custom input mounted across background snapshot updates.
      for (const btn of this.drawerEl.querySelectorAll("button")) {
        if (ui.pending) btn.setAttribute("aria-disabled", "true");
        else btn.removeAttribute("aria-disabled");
      }
      restoreFocus(this.root, savedFocus);
      return;
    }

    clear(this.drawerEl);
    if (ui.drawer === "menu") {
      this.lastCustomKey = "";
      this.renderMenuDrawer(snapshot, !!openBreak);
      if (drawerChanged && (prevDrawer === "custom" || prevDrawer === "pause")) {
        const triggerKey = prevDrawer === "custom" ? "open-custom" : "open-pause";
        const trigger = this.drawerEl.querySelector<HTMLElement>(`[data-focus-key="${triggerKey}"]`);
        trigger?.focus();
      } else {
        restoreActionFocus();
      }
    } else if (ui.drawer === "custom") {
      this.lastCustomKey = customKey;
      this.renderCustomDrawer(snapshot, drawerChanged);
      if (!drawerChanged) restoreFocus(this.root, savedFocus);
    } else if (ui.drawer === "pause") {
      this.lastCustomKey = locale;
      this.renderPauseDrawer(snapshot);
      if (drawerChanged) {
        this.drawerEl.querySelector<HTMLElement>("button")?.focus();
      } else {
        restoreActionFocus();
      }
    }
    if (drawerChanged && previous) {
      this.drawerEl.querySelectorAll<HTMLElement>(
        ui.drawer === "menu" ? ".volume-grid > button, .tool-grid > button" : ":scope > *",
      ).forEach((item, index) => {
        item.style.setProperty("--drawer-order", String(index));
        item.classList.add("widget-drawer-enter");
      });
    }
  }

  private stopEyesTimer(): void {
    if (!this.eyesTimer) return;
    clearInterval(this.eyesTimer.interval);
    this.eyesTimer.tone?.cancel();
    this.eyesTimer = null;
  }

  private pressEyesButton(id: string): void {
    if (this.lastSnapshot?.openBreak?.id !== id || this.controller.ui.pending) return;
    if (this.eyesTimer?.id === id) {
      this.finishEyesTimer(id);
      return;
    }
    this.eyesTimer = {
      id,
      deadline: Date.now() + 20_000,
      tone: this.lastSnapshot.breakSound ? new Tone() : null,
      interval: setInterval(() => {
        if (this.eyesTimer && Date.now() >= this.eyesTimer.deadline && !this.controller.ui.pending) {
          // Eyes that look away cannot see the end. Someone who presses Done early needs no signal.
          if (this.lastSnapshot?.breakSound) this.eyesTimer.tone?.play();
          this.finishEyesTimer(id);
        } else {
          this.updateEyesButton();
        }
      }, 100),
    };
    announce(t(this.lastSnapshot.locale, "ui.breaks.timerStarted"));
    this.updateEyesButton();
  }

  private finishEyesTimer(id: string): void {
    this.stopEyesTimer();
    if (this.lastSnapshot?.openBreak?.id !== id) return;
    announce(t(this.lastSnapshot.locale, "ui.breaks.timerEnded"));
    void this.controller.answerBreak(id, "done");
  }

  private updateEyesButton(): void {
    const button = this.contentEl.querySelector<HTMLButtonElement>("[data-eyes-id]");
    if (!button || !this.lastSnapshot) return;
    const running = this.eyesTimer?.id === button.dataset.eyesId ? this.eyesTimer : null;
    const remaining = running ? Math.max(0, running.deadline - Date.now()) : 20_000;
    const seconds = `${Math.ceil(remaining / 1000)} s`;
    if (button.textContent !== seconds) button.textContent = seconds;
    button.setAttribute("aria-label", t(this.lastSnapshot.locale, running ? "ui.breaks.done" : "ui.breaks.startTimer"));
    button.style.setProperty("--eyes-progress", `${100 - remaining / 200}%`);
    button.toggleAttribute("data-counting", !!running);
  }

  private buildStatus(icon: IconName, text: string, className: string, ariaLabel: string): HTMLElement {
    return el(
      "span",
      { className },
      [
        createIcon(icon, 15, 2.1),
        el("span", { text, attrs: { "aria-hidden": "true" } }),
        el("span", { className: "sr-only", text: ariaLabel }),
      ],
    );
  }

  private announceOnce(key: string, text: string): void {
    if (key === this.lastAnnouncedKey) return;
    this.lastAnnouncedKey = key;
    announce(text);
  }

  private renderMenuDrawer(snapshot: Snapshot, showQuick: boolean): void {
    const { locale, quickMl, snoozeMin, mode, paused, nextMs, openNoticeId, nextBreak, openBreak } = snapshot;
    const { ui } = this.controller;
    const presets = secondaryVolumes(quickMl);
    if (showQuick) presets.unshift(quickMl);
    const canSnooze = mode === "active" && (nextMs !== null || openNoticeId !== null);
    const canPause = mode === "active" || nextBreak !== null || openBreak !== null || paused !== null;

    const volGrid = el("div", { className: "volume-grid" });
    for (const ml of presets) {
      const label =
        ml === 1000
          ? t(locale, "ui.widget.oneLiter")
          : t(locale, "ui.widget.volumeMl", { ml: formatNumber(locale, ml) });
      volGrid.appendChild(
        el("button", {
          className: "chip",
          text: label,
          attrs: {
            type: "button",
            "data-focus-key": `vol-${ml}`,
            "aria-label":
              ml === 1000
                ? t(locale, "ui.widget.addOneLiterAria")
                : t(locale, "ui.widget.addVolumeAria", { ml: formatNumber(locale, ml) }),
            "aria-disabled": ui.pending ? "true" : undefined,
          },
          on: { click: () => void this.controller.log("water", ml) },
        }),
      );
    }
    volGrid.appendChild(
      el("button", {
        className: "chip",
        text: t(locale, "ui.widget.custom"),
        attrs: { type: "button", "data-focus-key": "open-custom", "aria-disabled": ui.pending ? "true" : undefined },
        on: { click: () => this.controller.setDrawer("custom") },
      }),
    );

    const isPaused = paused !== null;
    const toolGrid = el("div", { className: "tool-grid" }, [
      el(
        "button",
        {
          className: "tool-btn",
          attrs: {
            type: "button",
            "data-focus-key": "snooze",
            "aria-label": t(locale, "ui.widget.snoozeAria", { min: snoozeMin }),
            disabled: (!canSnooze && !ui.pending) || undefined,
            "aria-disabled": ui.pending ? "true" : undefined,
          },
          on: { click: () => void this.controller.snooze() },
        },
        [createIcon("snooze", 20, 2), el("span", { text: t(locale, "ui.widget.snoozeLabel", { min: snoozeMin }) })],
      ),
      el(
        "button",
        {
          className: "tool-btn",
          attrs: {
            type: "button",
            "data-focus-key": "open-pause",
            disabled: (!canPause && !ui.pending) || undefined,
            "aria-disabled": ui.pending ? "true" : undefined,
          },
          on: {
            click: () => {
              if (isPaused) void this.controller.pause("off");
              else this.controller.setDrawer("pause");
            },
          },
        },
        [
          createIcon(isPaused ? "play" : "pause", 20, 2),
          el("span", { text: t(locale, isPaused ? "ui.widget.resume" : "ui.widget.pause") }),
        ],
      ),
      el(
        "button",
        {
          className: "tool-btn",
          attrs: { type: "button", "data-focus-key": "history" },
          on: { click: () => void this.controller.openPanel("history") },
        },
        [createIcon("bars", 20, 2), el("span", { text: t(locale, "ui.widget.history") })],
      ),
      el(
        "button",
        {
          className: "tool-btn",
          attrs: { type: "button", "data-focus-key": "settings" },
          on: { click: () => void this.controller.openPanel("settings") },
        },
        [createIcon("gear", 20, 2), el("span", { text: t(locale, "ui.widget.settings") })],
      ),
    ]);

    this.drawerEl.append(volGrid, toolGrid);
  }

  private renderCustomDrawer(snapshot: Snapshot, focusInput: boolean): void {
    const { locale } = snapshot;
    const { ui } = this.controller;

    const { field: amountField, input } = createUnitField({
      id: "widget-custom-ml",
      value: this.customAmountDraft,
      unit: "ml",
      min: "1",
      max: "5000",
      step: "1",
      ariaLabel: t(locale, "ui.widget.amountLabel"),
      onInput: (val) => {
        this.customAmountDraft = val;
        if (this.customValidationError) {
          this.customValidationError = null;
          errEl.hidden = true;
        }
      },
    });

    const errEl = el("p", {
      className: "inline-error",
      text: this.customValidationError ?? "",
      attrs: { hidden: !this.customValidationError || undefined, role: "alert" },
    });

    const form = el(
      "form",
      {
        className: "drawer-form",
        on: {
          submit: (ev) => {
            ev.preventDefault();
            if (ui.pending) return;
            const parsed = Math.round(Number(input.value));
            if (!Number.isFinite(parsed) || parsed < 1 || parsed > 5000) {
              this.customValidationError = t(locale, "ui.widget.invalidVolume");
              errEl.textContent = this.customValidationError;
              errEl.hidden = false;
              input.focus();
              return;
            }
            this.customValidationError = null;
            void this.controller.log(ui.customKind, parsed, null);
          },
        },
      },
      [
        createSegmented({
          ariaLabel: t(locale, "ui.widget.drinkTypeLabel"),
          focusKey: "custom-drink",
          selected: ui.customKind,
          items: [
            { value: "water", label: t(locale, "ui.widget.water") },
            { value: "other", label: t(locale, "ui.widget.otherDrink") },
          ],
          onSelect: (kind) => {
            this.customAmountDraft = kind === "other" && this.customAmountDraft === "300" ? "150" : this.customAmountDraft;
            this.controller.setCustomKind(kind);
          },
        }),
        amountField,
        ui.customKind === "other"
          ? el("p", { className: "note", text: t(locale, "ui.widget.otherDrinkNote") })
          : false,
        errEl,
        el("div", { className: "actions-row" }, [
          el("button", {
            className: "btn btn--secondary",
            text: t(locale, "ui.widget.cancel"),
            attrs: { type: "button", "data-focus-key": "custom-cancel", "aria-disabled": ui.pending ? "true" : undefined },
            on: { click: () => this.controller.setDrawer("menu") },
          }),
          el("button", {
            className: "btn btn--primary",
            text: t(locale, "ui.widget.log"),
            attrs: { type: "submit", "data-focus-key": "custom-submit", "aria-disabled": ui.pending ? "true" : undefined },
          }),
        ]),
      ],
    );

    this.drawerEl.appendChild(form);
    if (focusInput) {
      requestAnimationFrame(() => input.focus());
    }
  }

  private renderPauseDrawer(snapshot: Snapshot): void {
    const { locale } = snapshot;
    const { ui } = this.controller;
    const options: { duration: PauseFor; label: string }[] = [
      { duration: "30m", label: t(locale, "ui.settings.pause30m") },
      { duration: "1h", label: t(locale, "ui.widget.pause1h") },
      { duration: "2h", label: t(locale, "ui.widget.pause2h") },
      { duration: "tomorrow", label: t(locale, "ui.widget.pauseTomorrow") },
      { duration: "forever", label: t(locale, "ui.widget.pauseForever") },
    ];

    const grid = el("div", { className: "pause-grid" });
    for (const opt of options) {
      grid.appendChild(
        el("button", {
          className: "chip",
          text: opt.label,
          attrs: { type: "button", "data-focus-key": `pause-${opt.duration}`, "aria-disabled": ui.pending ? "true" : undefined },
          on: { click: () => void this.controller.pause(opt.duration) },
        }),
      );
    }

    const editor = pauseEditor(locale, (deadline) => void this.controller.pause(deadline));
    grid.append(el("button", {
      className: "chip",
      text: t(locale, "ui.settings.until"),
      attrs: { type: "button", "data-focus-key": "pause-until" },
      on: { click: editor.show },
    }));
    this.drawerEl.append(
      el("h2", { className: "drawer-title", text: t(locale, "ui.widget.pauseTitle") }),
      grid,
      editor.form,
    );
  }
}
