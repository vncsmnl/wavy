import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Commands, Events } from "./contract";
import { toErrorCode } from "./i18n";

export type Unlisten = () => void;

type CommandArgs<K extends keyof Commands> = Commands[K][0];
type CommandResult<K extends keyof Commands> = Commands[K][1];

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function call<K extends keyof Commands>(
  name: K,
  ...rest: Record<string, never> extends CommandArgs<K> ? [] : [args: CommandArgs<K>]
): Promise<CommandResult<K>> {
  const args = (rest[0] ?? {}) as CommandArgs<K>;
  if (isTauri()) {
    try {
      return await invoke<CommandResult<K>>(name, args as Record<string, unknown>);
    } catch (err) {
      throw toErrorCode(err);
    }
  }

  // Dynamic import guarded by build-time flags so mock.ts is excluded from production dist/.
  if (import.meta.env.DEV || import.meta.env.MODE === "mock") {
    const mock = await import("./mock");
    return mock.mockCall(name, args);
  }

  throw "unsupported";
}

export async function on<K extends keyof Events>(
  event: K,
  handler: (payload: Events[K]) => void,
): Promise<Unlisten> {
  if (isTauri()) {
    try {
      return await listen<Events[K]>(event, (ev) => handler(ev.payload));
    } catch (err) {
      throw toErrorCode(err);
    }
  }

  if (import.meta.env.DEV || import.meta.env.MODE === "mock") {
    const mock = await import("./mock");
    return mock.mockOn(event, handler);
  }

  return () => {};
}
