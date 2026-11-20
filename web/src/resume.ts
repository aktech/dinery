// Resume on my computer: one project's work and Claude Code session packed
// as a script (`work_pack`, docs/work-handoff.md), and the commands that put
// it in place in the person's clone.

import { safeName } from "./recovery.ts";
import type { Request, WorkspaceInfo } from "./types.ts";

export interface ResumePlan {
	/** What the pack downloads as. */
	file: string;
	/** Runs the downloaded pack in a clone of the project. */
	script: string;
	/** The same with the dine CLI, which fetches the pack itself. */
	cli: string;
	/** The request for the piece of the pack from `offset`. */
	request: (offset: number) => Request;
	/** Over a WebSocket: the request for a one-time link to the pack of the sandbox on `machine`. */
	link: (machine: string) => Request;
}

/** A word the shell reads as itself, quoted when it holds anything else. */
const word = (s: string) => (/^[A-Za-z0-9._@+:,=/-]+$/.test(s) ? s : `'${s.replace(/'/g, `'\\''`)}'`);

/** How to resume `project` of `w`; `on` is the machine to name with `--on`, or null for none.
 * With one project, nothing names it: the op and `dine pull` take the only one. */
export function resumePlan(w: WorkspaceInfo, project: string, on: string | null): ResumePlan {
	const several = w.projects.length > 1;
	const file = `dine-resume-${safeName(w.name)}${several ? `-${safeName(project)}` : ""}.sh`;
	const cli = ["dine pull", word(w.id), ...(several ? [word(project)] : []), ...(on === null ? [] : ["--on", word(on)])].join(" ");
	return {
		file,
		script: `sh ~/Downloads/${file}`,
		cli,
		request: (offset) => (several ? { op: "work_pack", workspace: w.id, project, offset } : { op: "work_pack", workspace: w.id, offset }),
		link: (machine) => (several ? { op: "pack_link", machine, workspace: w.id, project } : { op: "pack_link", machine, workspace: w.id }),
	};
}

/** The machine `dine pull` names with `--on`: the app cannot tell which machine the person's CLI talks to,
 * so with more than one in the fleet it names the sandbox's own. */
export function resumeMachine(machines: number, name: string): string | null {
	return machines > 1 ? name : null;
}

/** Fetches the script at `url` and runs it; `stash` sets the person's own uncommitted changes aside first. */
export function curlLine(url: string, stash = false): string {
	return `curl -fsSL ${word(url)} | sh${stash ? " -s -- --stash" : ""}`;
}

/** The line that brings work from the person's computer to a new agent, from the app at `origin`. */
export function handoffLine(origin: string): string {
	return curlLine(`${origin.replace(/\/$/, "")}/handoff`);
}

/** The pack itself, as a file, behind a pack link. */
export function packFileUrl(url: string): string {
	return `${url.replace(/\/$/, "")}/pack`;
}

/** Whole seconds a link made at `madeMs`, good for `expiresSecs`, has left at `nowMs`; 0 once it expired. */
export function secondsLeft(madeMs: number, expiresSecs: number, nowMs: number): number {
	return Math.max(0, Math.ceil(expiresSecs - (nowMs - madeMs) / 1000));
}
