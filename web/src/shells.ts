// A shell is a login bash started in a running sandbox. It is an agent to
// dined, which marks it by its command line, but the app shows it as a shell:
// no working or needs-you state, no notifications, not counted as an agent.

import type { Link } from "./dine";
import type { Harness, Request, SandboxState } from "./types";

/** dined's `SHELL_LINE`: what its notifications also skip. */
export const SHELL_LINE = "bash -l";

export function isShell(h: Harness): boolean {
	return h.kind === "command" && h.line === SHELL_LINE;
}

/** The request that starts a shell in sandbox `workspace`. */
export function shellRequest(workspace: string): Request {
	return { op: "add_agent", workspace, agent: { harness: { kind: "command", line: SHELL_LINE }, prompt: null } };
}

/** Why a shell cannot open now, or null. */
export function shellUnavailable(state: SandboxState, link: Link, machine: string): string | null {
	if (link === "offline") return `Cannot reach ${machine}. Try again when it is back.`;
	if (link === "connecting") return `Connecting to ${machine}.`;
	if (state === "creating") return "The sandbox is still starting.";
	if (state === "restarting") return "The sandbox is restarting.";
	return state === "running" ? null : "Start the sandbox first.";
}
