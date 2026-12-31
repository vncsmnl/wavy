import type { BreakKind } from "./contract";

export const breakKinds = ["eyes", "posture", "move"] as const satisfies readonly BreakKind[];
