import { preferences as defaultPreferences } from "./fixtures";
import type {
  Commands,
  Day,
  DayStats,
  Entry,
  Evaluation,
  Events,
  FullSettings,
  Goal,
  GoalInput,
  History,
  Locale,
  Mode,
  Notice,
  PauseFor,
  PermissionState,
  Preferences,
  Profile,
  Snapshot,
} from "./contract";
import { addDays, formatDay, parseDay } from "./dom";
import { registerFallbackMessages } from "./i18n";

type CommandArgs<K extends keyof Commands> = Commands[K][0];
type CommandResult<K extends keyof Commands> = Commands[K][1];

// Dev/preview-only fallback lines matching docs/design/png/ in case messages.json lacks a key.
registerFallbackMessages({
  "pt-BR": {
    "widget.normal.1": "O copo tirou férias?",
    "widget.ignored.1": "Avisos sem registro.",
    "widget.goalMet.1": "Meta batida. Vai viver.",
    "widget.paused.1": "Fora do expediente.",
    "widget.asleep.1": "Até amanhã. Sem culpa.",
    "widget.zero.1": "Começamos do zero.",
    "widget.noGoal.1": "Sem meta ainda.",
    "widget.passive.1": "Só registro, sem avisos.",
    "widget.tooFast.1": "Avisos em espera.",
    "notice.2.2": "O copo tirou férias ou você esqueceu de me avisar?",
    "notice.3.2": "O botão de registrar não morde. Eu, talvez.",
    "notice.1.4": "Hora de uma pausa. Se já bebeu, é só registrar.",
    "notice.4.2": "Sem registro no sistema, para fins de auditoria, este copo não existiu.",
  },
  en: {
    "widget.normal.1": "Did the glass quit?",
    "widget.ignored.1": "No entry on file.",
    "widget.goalMet.1": "Goal met. Go live.",
    "widget.paused.1": "Off the clock.",
    "widget.asleep.1": "See you tomorrow.",
    "widget.zero.1": "A clean slate.",
    "widget.noGoal.1": "No goal yet.",
    "widget.passive.1": "Log only.",
    "widget.tooFast.1": "Reminders on hold.",
    "notice.2.2": "Did the glass quit, or did you forget to tell me?",
    "notice.3.2": "The log button doesn't bite. I might.",
    "notice.1.4": "Time for a break. Already had some? Just log it.",
    "notice.4.2": "With no entry on file, for audit purposes this glass never existed.",
  },
});

interface MockState {
  scene: string;
  locale: Locale;
  day: Day;
  nowMs: number;
  profile: Profile;
  preferences: Preferences;
  goal: Goal | null;
  entries: Entry[];
  notices: Notice[];
  paused: { untilMs: number | null } | null;
  level: 1 | 2 | 3 | 4;
  ignored: number;
  onboarded: boolean;
  autostart: boolean;
  notifications: PermissionState;
  tray: boolean;
  failSaves: boolean;
  messageId: string;
  openNoticeId: string | null;
  openBreak: Snapshot["openBreak"];
  snoozedBreak: Snapshot["nextBreak"];
  nextMs: number | null;
  importToken: string | null;
  seenIds: Set<string>;
}

const listeners: { [K in keyof Events]: Set<(payload: Events[K]) => void> } = {
  "wavy://changed": new Set(),
  "wavy://fault": new Set(),
  "wavy://panel": new Set(),
};

function emit<K extends keyof Events>(event: K, payload: Events[K]): void {
  for (const fn of listeners[event]) fn(payload);
}

function localMs(day: Day, hour: number, minute: number): number {
  const { year, month, day: d } = parseDay(day);
  return new Date(year, month - 1, d, hour, minute, 0, 0).getTime();
}

function roundHalfUp50(value: number): number {
  return Math.floor((value + 25) / 50) * 50;
}

function wakingMinutes(prefs: Preferences): number {
  const diff = prefs.sleepMin - prefs.wakeMin;
  return diff > 0 ? diff : diff + 1440;
}

function computeInterval(pureMl: number, prefs: Preferences): number {
  const n = Math.max(1, Math.ceil(pureMl / prefs.quickMl));
  return Math.max(30, Math.ceil(wakingMinutes(prefs) / n));
}

function evaluateMock(
  profile: Profile,
  prefs: Preferences,
  foodMl: number | null,
  drinksMl: number | null,
): Evaluation {
  if (profile.screening === "yes") {
    return { status: "blocked", reason: "health", totalMl: null, foodMl: null, drinksMl: null, pureMl: null, intervalMin: null };
  }
  if (profile.age !== null && profile.age < 18) {
    return { status: "blocked", reason: "underage", totalMl: null, foodMl: null, drinksMl: null, pureMl: null, intervalMin: null };
  }
  if (profile.screening === "unsure") {
    return { status: "insufficient", reason: "unsure", totalMl: null, foodMl: null, drinksMl: null, pureMl: null, intervalMin: null };
  }
  if (profile.screening === null) {
    return { status: "insufficient", reason: "notAsked", totalMl: null, foodMl: null, drinksMl: null, pureMl: null, intervalMin: null };
  }
  if (
    profile.age === null ||
    profile.sex === null ||
    profile.heat === "unknown" ||
    profile.activity === "unknown"
  ) {
    return { status: "insufficient", reason: "missingData", totalMl: null, foodMl: null, drinksMl: null, pureMl: null, intervalMin: null };
  }
  if (profile.activity !== "moderate" || profile.heat !== "moderate") {
    return { status: "insufficient", reason: "outsideReference", totalMl: null, foodMl: null, drinksMl: null, pureMl: null, intervalMin: null };
  }

  const totalMl = profile.sex === "m" ? 2500 : 2000;
  const resolvedFood = foodMl ?? Math.round(totalMl * 0.2);
  if (drinksMl === null) {
    return { status: "insufficient", reason: "missingDrinks", totalMl, foodMl: resolvedFood, drinksMl: null, pureMl: null, intervalMin: null };
  }
  const raw = totalMl - resolvedFood - drinksMl;
  const pureMl = raw > 0 ? roundHalfUp50(raw) : 0;
  if (pureMl <= 0) {
    return { status: "insufficient", reason: "nothingLeft", totalMl, foodMl: resolvedFood, drinksMl, pureMl: null, intervalMin: null };
  }
  const status = profile.weightG !== null && profile.heightMm !== null ? "complete" : "partial";
  return {
    status,
    reason: "ready",
    totalMl,
    foodMl: resolvedFood,
    drinksMl,
    pureMl,
    intervalMin: computeInterval(pureMl, prefs),
  };
}

function modeFor(profile: Profile, goal: Goal | null): Mode {
  if (profile.screening === "yes" || profile.screening === "unsure") return "passive";
  if (profile.age !== null && profile.age < 18) return "passive";
  if (!goal || goal.pureMl === null) return "noGoal";
  return "active";
}

function buildInitialState(): MockState {
  const params = new URLSearchParams(typeof window !== "undefined" ? window.location.search : "");
  const scene = params.get("scene") ?? "normal";
  const langParam = params.get("lang");
  const locale: Locale = langParam === "en" ? "en" : "pt-BR";
  const notifParam = params.get("notif");
  const notifications: PermissionState =
    notifParam === "denied" || notifParam === "unknown" || notifParam === "unsupported"
      ? notifParam
      : "granted";
  const tray = params.get("tray") !== "0";

  const day: Day = "2026-12-30";
  const nowMs = localMs(day, 16, 15);
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone || "America/Sao_Paulo";

  const preferences: Preferences = {
    ...structuredClone(defaultPreferences),
    language: langParam === "en" ? "en" : langParam === "pt-BR" ? "pt-BR" : "system",
  };

  const profile: Profile = {
    age: 30,
    sex: "m",
    weightG: null,
    heightMm: null,
    activity: "moderate",
    heat: "moderate",
    screening: "no",
    professionalMl: null,
  };

  let goal: Goal | null = {
    id: "goal-1",
    effectiveDay: "2026-12-01",
    method: "efsa2010-v1",
    pureMl: 2000,
    totalMl: 2500,
    foodMl: 500,
    drinksMl: 0,
    createdMs: localMs("2026-12-01", 8, 0),
  };

  // Seed history matching history.png for normal/ignored/paused/etc.
  const entries: Entry[] = [
    { id: "e-today-1", kind: "water", label: null, ml: 500, occurredMs: localMs(day, 8, 5), zone, day },
    { id: "e-today-2", kind: "water", label: null, ml: 500, occurredMs: localMs(day, 14, 3), zone, day },
    { id: "e-today-3", kind: "other", label: locale === "pt-BR" ? "Café" : "Coffee", ml: 150, occurredMs: localMs(day, 14, 20), zone, day },
  ];

  // Historical week bars (Q, S, S, D, S, T, Hoje) matching history.png.
  const pastDays: [number, number][] = [
    [-6, 1750],
    [-5, 900],
    [-4, 2000],
    [-3, 2100],
    [-2, 2250],
    [-1, 2000],
  ];
  for (const [offset, ml] of pastDays) {
    const d = addDays(day, offset);
    entries.push({
      id: `e-hist-${offset}`,
      kind: "water",
      label: null,
      ml,
      occurredMs: localMs(d, 13, 0),
      zone,
      day: d,
    });
  }

  // Fill earlier December days to get 18 days met in month view (like history.png).
  const belowDays = new Set([3, 8, 9, 10, 13, 15, 17, 20, 22, 24, 25]);
  for (let dNum = 1; dNum <= 23; dNum += 1) {
    const d = formatDay(2026, 12, dNum);
    entries.push({
      id: `e-dec-${dNum}`,
      kind: "water",
      label: null,
      ml: belowDays.has(dNum) ? 1200 : 2000,
      occurredMs: localMs(d, 12, 0),
      zone,
      day: d,
    });
  }

  const notices: Notice[] = [
    {
      id: "n-4",
      kind: "normal",
      attemptedMs: localMs(day, 16, 0),
      level: 2,
      messageId: "notice.2.2",
      status: "accepted",
      response: null,
      resolvedMs: null,
    },
    {
      id: "n-3",
      kind: "normal",
      attemptedMs: localMs(day, 14, 0),
      level: 1,
      messageId: "notice.1.4",
      status: "accepted",
      response: "logged",
      resolvedMs: localMs(day, 14, 3),
    },
    {
      id: "n-2",
      kind: "normal",
      attemptedMs: localMs(day, 12, 0),
      level: 3,
      messageId: "notice.3.2",
      status: "accepted",
      response: "ignored",
      resolvedMs: localMs(day, 12, 10),
    },
    {
      id: "n-1",
      kind: "normal",
      attemptedMs: localMs(day, 10, 0),
      level: 2,
      messageId: "notice.2.3",
      status: "accepted",
      response: "ignored",
      resolvedMs: localMs(day, 10, 10),
    },
  ];

  const state: MockState = {
    scene,
    locale,
    day,
    nowMs,
    profile,
    preferences,
    goal,
    entries,
    notices,
    paused: null,
    level: 3,
    ignored: 0,
    onboarded: true,
    autostart: true,
    notifications,
    tray,
    failSaves: false,
    messageId: "widget.normal.1",
    openNoticeId: "n-4",
    openBreak: null,
    snoozedBreak: null,
    nextMs: localMs(day, 18, 0),
    importToken: null,
    seenIds: new Set(entries.map((e) => e.id)),
  };

  const setTodayWater = (ml: number): void => {
    state.entries = state.entries.filter((e) => !(e.day === day && e.kind === "water"));
    if (ml > 0) {
      const entry: Entry = {
        id: "e-scene-water",
        kind: "water",
        label: null,
        ml,
        occurredMs: localMs(day, 14, 3),
        zone,
        day,
      };
      state.entries.push(entry);
      state.seenIds.add(entry.id);
    }
  };

  switch (scene) {
    case "ignored":
      state.ignored = 2;
      state.messageId = "widget.ignored.1";
      break;
    case "goal":
      setTodayWater(2000);
      state.nextMs = localMs(addDays(day, 1), 8, 0);
      state.messageId = "widget.goalMet.1";
      state.openNoticeId = null;
      break;
    case "paused":
      state.paused = { untilMs: localMs(addDays(day, 1), 9, 0) };
      state.messageId = "widget.paused.1";
      state.openNoticeId = null;
      break;
    case "asleep":
      setTodayWater(1750);
      state.nowMs = localMs(day, 23, 15);
      state.nextMs = localMs(addDays(day, 1), 7, 0);
      state.messageId = "widget.asleep.1";
      state.openNoticeId = null;
      break;
    case "dayoff":
      // 2026-12-30 is a Wednesday; the scene only needs a next reminder some days away.
      state.preferences.weekend = { mode: "off" };
      state.nextMs = localMs(addDays(day, 5), 8, 0);
      state.openNoticeId = null;
      break;
    case "zero":
      state.entries = [];
      state.notices = [];
      state.seenIds.clear();
      state.nextMs = localMs(day, 8, 0);
      state.messageId = "widget.zero.1";
      state.openNoticeId = null;
      break;
    case "nogoal":
      state.goal = null;
      setTodayWater(500);
      state.nextMs = null;
      state.messageId = "widget.noGoal.1";
      state.openNoticeId = null;
      break;
    case "passive":
      state.profile = { ...profile, screening: "yes", professionalMl: 1200 };
      state.goal = null;
      setTodayWater(750);
      state.nextMs = null;
      state.messageId = "widget.passive.1";
      state.openNoticeId = null;
      break;
    case "error":
      state.failSaves = true;
      break;
    case "break":
      state.preferences.breaks.eyes.alert = "quiet";
      state.openBreak = {
        id: "break:00000000-0000-4000-8000-000000000001",
        kind: "eyes",
        messageId: "break.eyes.soft.1",
        canSnooze: true,
      };
      state.openNoticeId = null;
      break;
    case "firstrun":
      state.onboarded = false;
      state.profile = {
        age: null,
        sex: null,
        weightG: null,
        heightMm: null,
        activity: "moderate",
        heat: "unknown",
        screening: null,
        professionalMl: null,
      };
      state.goal = null;
      state.entries = [];
      state.notices = [];
      state.seenIds.clear();
      state.nextMs = null;
      state.messageId = "widget.noGoal.1";
      state.openNoticeId = null;
      break;
    default:
      break;
  }

  return state;
}

let state: MockState = buildInitialState();

function buildSnapshot(): Snapshot {
  const breakKinds = ["move", "eyes", "posture"] as const;
  const nextBreak = breakKinds.filter((kind) => state.preferences.breaks[kind].alert !== "off")
    .map((kind) => ({ kind, atMs: state.nowMs + state.preferences.breaks[kind].everyMin * 60_000 }))
    .sort((a, b) => a.atMs - b.atMs)[0] ?? null;
  let pureMl = 0;
  let otherMl = 0;
  for (const e of state.entries) {
    if (e.day !== state.day) continue;
    if (e.kind === "water") pureMl += e.ml;
    else otherMl += e.ml;
  }
  const mode = modeFor(state.profile, state.goal);
  const goalMl = mode === "active" ? (state.goal?.pureMl ?? null) : null;

  let hold: Snapshot["hold"] = null;
  if (state.paused) hold = "paused";
  else if (mode === "active" && goalMl !== null && pureMl >= goalMl) hold = "goalMet";
  else if (state.scene === "asleep") hold = "asleep";
  else if (state.scene === "dayoff") hold = "dayOff";

  let messageId = state.messageId;
  if (hold === "paused") messageId = "widget.paused.1";
  else if (hold === "goalMet") messageId = "widget.goalMet.1";
  else if (hold === "asleep") messageId = "widget.asleep.1";
  else if (hold === "dayOff") messageId = "widget.dayOff.1";
  else if (mode === "passive") messageId = "widget.passive.1";
  else if (mode === "noGoal") messageId = "widget.noGoal.1";
  else if (pureMl === 0) messageId = "widget.zero.1";
  else if (state.ignored > 0) messageId = "widget.ignored.1";
  else messageId = "widget.normal.1";

  return {
    day: state.day,
    pureMl,
    otherMl,
    goalMl,
    mode,
    hold,
    nextMs: mode === "active" && hold !== "paused" ? state.nextMs : null,
    paused: state.paused,
    level: state.level,
    ignored: state.ignored,
    messageId,
    openNoticeId: mode === "active" ? state.openNoticeId : null,
    nextBreak: state.onboarded && !state.paused && state.scene !== "asleep" ? (state.snoozedBreak ?? nextBreak) : null,
    openBreak: state.openBreak,
    waterDueNow: false,
    intervalMin: goalMl && state.scene !== "dayoff" ? computeInterval(goalMl, state.preferences) : null,
    quickMl: state.preferences.quickMl,
    snoozeMin: state.preferences.snoozeMin,
    breakSound: state.preferences.breakSound,
    onboarded: state.onboarded,
    availableUpdate: null,
    locale: state.locale,
    theme: state.preferences.theme,
  };
}

function resolveGoalMock(profile: Profile, prefs: Preferences, input: GoalInput): Goal | null {
  if (input.method === "off") return null;
  if (profile.screening === "yes" || profile.screening === "unsure") throw "healthBlocked";
  if (profile.age !== null && profile.age < 18) throw "healthBlocked";

  if (input.method === "manual") {
    if (input.pureMl <= 0 || input.pureMl > 10_000) throw "invalidInput";
    const perHour = input.pureMl / (wakingMinutes(prefs) / 60);
    if (perHour >= 700) throw "unsafeGoal";
    return {
      id: `goal-${Date.now()}`,
      effectiveDay: state.day,
      method: "manual",
      pureMl: input.pureMl,
      totalMl: null,
      foodMl: null,
      drinksMl: null,
      createdMs: Date.now(),
    };
  }

  const ev = evaluateMock(profile, prefs, input.foodMl, input.drinksMl);
  if (ev.pureMl === null) throw "invalidInput";
  const perHour = ev.pureMl / (wakingMinutes(prefs) / 60);
  if (perHour >= 700) throw "unsafeGoal";
  return {
    id: `goal-${Date.now()}`,
    effectiveDay: state.day,
    method: "efsa2010-v1",
    pureMl: ev.pureMl,
    totalMl: ev.totalMl,
    foodMl: ev.foodMl,
    drinksMl: ev.drinksMl,
    createdMs: Date.now(),
  };
}

function buildHistory(from: Day, to: Day): History {
  const days: DayStats[] = [];
  let cursor = from;
  while (cursor <= to) {
    let pureMl = 0;
    let otherMl = 0;
    for (const e of state.entries) {
      if (e.day !== cursor) continue;
      if (e.kind === "water") pureMl += e.ml;
      else otherMl += e.ml;
    }
    const mode = modeFor(state.profile, state.goal);
    const goalMl = mode === "active" ? (state.goal?.pureMl ?? null) : null;
    days.push({
      day: cursor,
      pureMl,
      otherMl,
      goalMl,
      met: goalMl !== null && pureMl >= goalMl,
    });
    cursor = addDays(cursor, 1);
  }

  const entries = state.entries
    .filter((e) => e.day >= from && e.day <= to)
    .sort((a, b) => b.occurredMs - a.occurredMs);

  const notices = state.notices
    .filter((n) => {
      const d = new Date(n.attemptedMs);
      const day = formatDay(d.getFullYear(), d.getMonth() + 1, d.getDate());
      return day >= from && day <= to;
    })
    .sort((a, b) => b.attemptedMs - a.attemptedMs);

  // Average over the last 7 finished days (up to yesterday relative to state.day).
  const finishedDays: number[] = [];
  for (let i = 1; i <= 7; i += 1) {
    const d = addDays(state.day, -i);
    let pure = 0;
    for (const e of state.entries) {
      if (e.day === d && e.kind === "water") pure += e.ml;
    }
    finishedDays.push(pure);
  }
  const hasAny = state.entries.length > 0;
  const averageMl = hasAny
    ? Math.round(finishedDays.reduce((a, b) => a + b, 0) / finishedDays.length)
    : null;

  let streak = 0;
  const mode = modeFor(state.profile, state.goal);
  if (mode === "active" && state.goal?.pureMl) {
    const todayPure = state.entries
      .filter((e) => e.day === state.day && e.kind === "water")
      .reduce((sum, e) => sum + e.ml, 0);
    if (todayPure >= state.goal.pureMl) streak += 1;
    let check = addDays(state.day, -1);
    for (let i = 0; i < 60; i += 1) {
      const pure = state.entries
        .filter((e) => e.day === check && e.kind === "water")
        .reduce((sum, e) => sum + e.ml, 0);
      if (pure >= state.goal.pureMl) {
        streak += 1;
        check = addDays(check, -1);
      } else {
        break;
      }
    }
  }

  return { days, entries, notices, streak, averageMl };
}

function buildFullSettings(): FullSettings {
  return {
    profile: { ...state.profile },
    preferences: { ...state.preferences },
    goal: state.goal ? { ...state.goal } : null,
    evaluation: evaluateMock(state.profile, state.preferences, state.goal?.foodMl ?? null, state.goal?.drinksMl ?? 0),
    autostart: state.autostart,
    notifications: state.notifications,
    tray: state.tray,
    version: "0.1.0",
  };
}

function pauseUntilFor(duration: PauseFor): { untilMs: number | null } | null {
  if (typeof duration === "object") return duration;
  if (duration === "30m") return { untilMs: state.nowMs + 1_800_000 };
  if (duration === "off") return null;
  if (duration === "forever") return { untilMs: null };
  if (duration === "1h") return { untilMs: state.nowMs + 3_600_000 };
  if (duration === "2h") return { untilMs: state.nowMs + 7_200_000 };
  const wakeHour = Math.floor(state.preferences.wakeMin / 60);
  const wakeMin = state.preferences.wakeMin % 60;
  return { untilMs: localMs(addDays(state.day, 1), wakeHour, wakeMin) };
}

function publish(): Snapshot {
  const snap = buildSnapshot();
  emit("wavy://changed", snap);
  return snap;
}

export async function mockCall<K extends keyof Commands>(
  name: K,
  args: CommandArgs<K>,
): Promise<CommandResult<K>> {
  switch (name) {
    case "get_snapshot":
      return buildSnapshot() as CommandResult<K>;

    case "add_entry": {
      if (state.failSaves) throw "storage";
      const { entry } = args as CommandArgs<"add_entry">;
      if (entry.ml <= 0 || entry.ml > 5000) throw "invalidInput";
      if (state.seenIds.has(entry.id)) {
        return publish() as CommandResult<K>;
      }
      const occurredMs = entry.occurredMs ?? state.nowMs;
      const d = new Date(occurredMs);
      const day = formatDay(d.getFullYear(), d.getMonth() + 1, d.getDate());
      const zone = Intl.DateTimeFormat().resolvedOptions().timeZone || "America/Sao_Paulo";
      state.entries.push({
        id: entry.id,
        kind: entry.kind,
        label: entry.label,
        ml: entry.ml,
        occurredMs,
        zone,
        day,
      });
      state.seenIds.add(entry.id);
      if (state.level > 1) state.level = (state.level - 1) as 1 | 2 | 3 | 4;
      return publish() as CommandResult<K>;
    }

    case "edit_entry": {
      const { edit } = args as CommandArgs<"edit_entry">;
      if (edit.ml <= 0 || edit.ml > 5000) throw "invalidInput";
      const idx = state.entries.findIndex((e) => e.id === edit.id);
      if (idx === -1) throw "notFound";
      const prev = state.entries[idx]!;
      const d = new Date(edit.occurredMs);
      state.entries[idx] = {
        ...prev,
        kind: edit.kind,
        ml: edit.ml,
        label: edit.label,
        occurredMs: edit.occurredMs,
        day: formatDay(d.getFullYear(), d.getMonth() + 1, d.getDate()),
      };
      return publish() as CommandResult<K>;
    }

    case "delete_entry": {
      const { id } = args as CommandArgs<"delete_entry">;
      const idx = state.entries.findIndex((e) => e.id === id);
      if (idx === -1) throw "notFound";
      state.entries.splice(idx, 1);
      return publish() as CommandResult<K>;
    }

    case "check_updates": throw new Error("offline");
    case "open_update": return undefined as CommandResult<K>;
    case "get_settings":
      return buildFullSettings() as CommandResult<K>;

    case "save_preferences": {
      const { preferences } = args as CommandArgs<"save_preferences">;
      state.preferences = structuredClone(preferences);
      if (state.openBreak && preferences.breaks[state.openBreak.kind].alert === "off") {
        state.openBreak = null;
      }
      if (state.snoozedBreak && preferences.breaks[state.snoozedBreak.kind].alert === "off") {
        state.snoozedBreak = null;
      }
      if (preferences.language === "en") state.locale = "en";
      else if (preferences.language === "pt-BR") state.locale = "pt-BR";
      state.level = preferences.initialLevel;
      return publish() as CommandResult<K>;
    }

    case "set_autostart": {
      const { enabled } = args as CommandArgs<"set_autostart">;
      state.autostart = enabled;
      return enabled as CommandResult<K>;
    }

    case "evaluate_profile": {
      const { profile, foodMl, drinksMl } = args as CommandArgs<"evaluate_profile">;
      return evaluateMock(profile, state.preferences, foodMl, drinksMl) as CommandResult<K>;
    }

    case "save_profile": {
      const { profile, goal } = args as CommandArgs<"save_profile">;
      state.profile = { ...profile };
      state.goal = resolveGoalMock(profile, state.preferences, goal);
      state.onboarded = true;
      state.nextMs = modeFor(state.profile, state.goal) === "active" ? localMs(state.day, 18, 0) : null;
      return publish() as CommandResult<K>;
    }

    case "get_history": {
      const { from, to } = args as CommandArgs<"get_history">;
      return buildHistory(from, to) as CommandResult<K>;
    }

    case "snooze": {
      state.nextMs = state.nowMs + state.preferences.snoozeMin * 60_000;
      return publish() as CommandResult<K>;
    }

    case "pause": {
      const { duration } = args as CommandArgs<"pause">;
      state.paused = pauseUntilFor(duration);
      state.openBreak = null;
      state.snoozedBreak = null;
      return publish() as CommandResult<K>;
    }

    case "request_notifications": {
      if (state.notifications === "unknown") state.notifications = "granted";
      return state.notifications as CommandResult<K>;
    }

    case "answer_break": {
      const { id, response } = args as CommandArgs<"answer_break">;
      const open = state.openBreak;
      if (!open || id !== open.id || (response === "snoozed" && !open.canSnooze)) {
        return buildSnapshot() as CommandResult<K>;
      }
      if (response === "snoozed" && state.preferences.breaks[open.kind].alert !== "off") {
        state.snoozedBreak = { kind: open.kind, atMs: state.nowMs + state.preferences.snoozeMin * 60_000 };
      }
      state.openBreak = null;
      return publish() as CommandResult<K>;
    }

    case "test_break":
    case "test_notification": {
      const kind = name === "test_break" ? (args as CommandArgs<"test_break">).kind : null;
      const tone = state.preferences.initialLevel <= 2 ? "soft" : "sharp";
      const notice: Notice = {
        id: kind ? `break:${crypto.randomUUID()}` : `n-test-${Date.now()}`,
        kind: "test",
        attemptedMs: Date.now(),
        level: state.preferences.initialLevel,
        messageId: kind ? `break.${kind}.${tone}.1` : `notice.${state.preferences.initialLevel}.2`,
        status: "accepted",
        response: null,
        resolvedMs: null,
      };
      if (kind) {
        state.openBreak = { id: notice.id, kind, messageId: notice.messageId, canSnooze: true };
        publish();
      }
      return notice as CommandResult<K>;
    }

    case "export_data":
      return state.entries.length as CommandResult<K>;

    case "backup_now":
      return null as CommandResult<K>;

    case "preview_import": {
      state.importToken = crypto.randomUUID();
      return {
        token: state.importToken,
        schemaVersion: 4,
        entries: state.entries.length,
      } as CommandResult<K>;
    }

    case "discard_import": {
      if (state.importToken === (args as CommandArgs<"discard_import">).token) state.importToken = null;
      return null as CommandResult<K>;
    }

    case "apply_import": {
      if (state.importToken !== (args as CommandArgs<"apply_import">).token) throw "notFound";
      state.importToken = null;
      state.paused = { untilMs: null };
      return publish() as CommandResult<K>;
    }

    case "erase_all": {
      state.importToken = null;
      state.entries = [];
      state.notices = [];
      state.goal = null;
      state.paused = null;
      state.onboarded = false;
      state.openBreak = null;
      state.snoozedBreak = null;
      state.autostart = false;
      state.seenIds.clear();
      state.profile = {
        age: null,
        sex: null,
        weightG: null,
        heightMm: null,
        activity: "moderate",
        heat: "unknown",
        screening: null,
        professionalMl: null,
      };
      return publish() as CommandResult<K>;
    }

    case "open_panel": {
      const { panel } = args as CommandArgs<"open_panel">;
      emit("wavy://panel", panel);
      return null as CommandResult<K>;
    }

    case "resize_widget":
    case "close_window":
    case "quit":
      return null as CommandResult<K>;

    default:
      throw "unsupported";
  }
}

export async function mockOn<K extends keyof Events>(
  event: K,
  handler: (payload: Events[K]) => void,
): Promise<() => void> {
  listeners[event].add(handler);
  return () => {
    listeners[event].delete(handler);
  };
}
