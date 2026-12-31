// Mirrors crates/core/src/models.rs. fixtures.ts is generated from Rust and checked against these types.

export type Ms = number;
export type Day = string;
export type Kind = "water" | "other";
export type Mode = "active" | "noGoal" | "passive";
export type Hold = "goalMet" | "paused" | "asleep" | "dayOff" | "tooFast";
export type Level = 1 | 2 | 3 | 4;
export type Locale = "en" | "pt-BR";
export type PausePreset = "30m" | "1h" | "2h" | "tomorrow" | "forever" | "off";
export type PauseFor = PausePreset | { untilMs: Ms };
export type Panel = "onboarding" | "history" | "settings";
export type PermissionState = "granted" | "denied" | "unknown" | "unsupported";

export type Alert = "off" | "quiet" | "notify";
export type BreakKind = "eyes" | "posture" | "move";
export type BreakResponse = "done" | "snoozed";

export interface BreakSetting {
  alert: Alert;
  everyMin: number;
}

export type BreakPreferences = Record<BreakKind, BreakSetting>;

export interface NextBreak {
  kind: BreakKind;
  atMs: Ms;
}

export interface OpenBreak {
  id: string;
  kind: BreakKind;
  messageId: string;
  canSnooze: boolean;
}

export interface Snapshot {
  day: Day;
  pureMl: number;
  otherMl: number;
  goalMl: number | null;
  mode: Mode;
  hold: Hold | null;
  nextMs: Ms | null;
  /** `untilMs: null` means until the user resumes. */
  paused: { untilMs: Ms | null } | null;
  level: Level;
  ignored: number;
  /** Catalogue key of the widget line. */
  messageId: string;
  openNoticeId: string | null;
  waterDueNow: boolean;
  nextBreak: NextBreak | null;
  openBreak: OpenBreak | null;
  intervalMin: number | null;
  quickMl: number;
  snoozeMin: number;
  breakSound: boolean;
  onboarded: boolean;
  availableUpdate: string | null;
  locale: Locale;
  theme: Preferences["theme"];
}

export interface Entry {
  id: string;
  kind: Kind;
  label: string | null;
  ml: number;
  occurredMs: Ms;
  zone: string;
  day: Day;
}

export interface NewEntry {
  id: string;
  kind: Kind;
  ml: number;
  label: string | null;
  /** null means now. */
  occurredMs: Ms | null;
}

export type EntryEdit = Pick<Entry, "id" | "kind" | "ml" | "label" | "occurredMs">;

export interface Profile {
  age: number | null;
  sex: "m" | "f" | null;
  weightG: number | null;
  heightMm: number | null;
  activity: "low" | "moderate" | "high" | "unknown";
  heat: "moderate" | "hot" | "cold" | "unknown";
  /** null means not asked yet. */
  screening: "yes" | "no" | "unsure" | null;
  professionalMl: number | null;
}

/** Waking hours on Saturday and Sunday. */
export type Weekend =
  | { mode: "same" }
  | { mode: "own"; wakeMin: number; sleepMin: number }
  | { mode: "off" };

export interface Preferences {
  /** Minutes after midnight. */
  wakeMin: number;
  sleepMin: number;
  weekend: Weekend;
  checkUpdates: boolean;
  quickMl: number;
  snoozeMin: number;
  initialLevel: Level;
  sound: boolean;
  language: "system" | "pt-BR" | "en";
  theme: "system" | "light" | "dark";
  breaks: BreakPreferences;
  waterAlert: Alert;
  breakSound: boolean;
}

export type Reason =
  | "ready" | "health" | "underage" | "unsure" | "notAsked"
  | "missingData" | "outsideReference" | "missingDrinks" | "nothingLeft";

export interface Evaluation {
  status: "complete" | "partial" | "insufficient" | "blocked";
  reason: Reason;
  totalMl: number | null;
  foodMl: number | null;
  drinksMl: number | null;
  pureMl: number | null;
  intervalMin: number | null;
}

export type Method = "off" | "manual" | "efsa2010-v1";

export type GoalInput =
  | { method: "off" }
  | { method: "manual"; pureMl: number }
  | { method: "efsa2010-v1"; foodMl: number; drinksMl: number };

export interface Goal {
  id: string;
  effectiveDay: Day;
  method: Method;
  pureMl: number | null;
  totalMl: number | null;
  foodMl: number | null;
  drinksMl: number | null;
  createdMs: Ms;
}

export interface Settings {
  profile: Profile;
  preferences: Preferences;
  goal: Goal | null;
  evaluation: Evaluation;
}

/** What get_settings returns: stored settings plus what the system reports. */
export interface FullSettings extends Settings {
  autostart: boolean;
  notifications: PermissionState;
  /** False on GNOME without a tray extension. */
  tray: boolean;
  version: string;
}

export interface DayStats {
  day: Day;
  pureMl: number;
  otherMl: number;
  goalMl: number | null;
  met: boolean;
}

export interface Notice {
  id: string;
  kind: "normal" | "snooze" | "test";
  attemptedMs: Ms;
  level: Level;
  messageId: string;
  status: "reserved" | "accepted" | "failed" | "unknown";
  response: "logged" | "snoozed" | "ignored" | "cancelled" | null;
  resolvedMs: Ms | null;
}

export interface History {
  /** Oldest first, one per day. */
  days: DayStats[];
  /** Newest first. */
  entries: Entry[];
  notices: Notice[];
  streak: number;
  averageMl: number | null;
}

export interface ImportPreview {
  token: string;
  schemaVersion: number;
  entries: number;
}

export type ErrorCode =
  | "invalidInput" | "notFound" | "healthBlocked" | "unsafeGoal" | "permissionDenied"
  | "unsupported" | "storage" | "invalidBackup" | "exportTooLarge" | "newerSchema" | "cancelled" | "internal";

/** Every command: argument object and result. A rejected call rejects with an ErrorCode string. */
export interface Commands {
  get_snapshot: [Record<string, never>, Snapshot];
  add_entry: [{ entry: NewEntry }, Snapshot];
  edit_entry: [{ edit: EntryEdit }, Snapshot];
  delete_entry: [{ id: string }, Snapshot];
  check_updates: [Record<string, never>, string | null];
  open_update: [Record<string, never>, void];
  get_settings: [Record<string, never>, FullSettings];
  save_preferences: [{ preferences: Preferences }, Snapshot];
  set_autostart: [{ enabled: boolean }, boolean];
  evaluate_profile: [{ profile: Profile; foodMl: number | null; drinksMl: number | null }, Evaluation];
  save_profile: [{ profile: Profile; goal: GoalInput }, Snapshot];
  get_history: [{ from: Day; to: Day }, History];
  snooze: [{ noticeId: string | null }, Snapshot];
  pause: [{ duration: PauseFor }, Snapshot];
  request_notifications: [Record<string, never>, PermissionState];
  test_notification: [Record<string, never>, Notice];
  test_break: [{ kind: BreakKind }, Notice];
  answer_break: [{ id: string; response: BreakResponse }, Snapshot];
  /** Rejects with "cancelled" when the user closes the file dialog. Resolves to the entry count. */
  export_data: [{ format: "json" | "csv" }, number];
  backup_now: [Record<string, never>, null];
  preview_import: [Record<string, never>, ImportPreview];
  discard_import: [{ token: string }, null];
  apply_import: [{ token: string }, Snapshot];
  erase_all: [{ confirmed: true }, Snapshot];
  open_panel: [{ panel: Panel }, null];
  /** The widget reports its content height so the window fits it. An open form keeps it on screen. */
  resize_widget: [{ height: number; form: boolean }, null];
  start_dragging: [Record<string, never>, null];
  close_window: [Record<string, never>, null];
  quit: [Record<string, never>, null];
}

/** Events. `wavy://panel` asks an already open panel window to switch screens. */
export interface Events {
  "wavy://changed": Snapshot;
  "wavy://fault": ErrorCode;
  "wavy://panel": Panel;
}
