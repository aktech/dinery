// How a machine's link reads on screen. A watch that drops does not make the
// machine offline: it keeps its agents, reconnecting, and turns offline only
// when it has not come back within GRACE_MS. Restarts (deploys) take a second
// or two, so they never show as offline.

import type { AgentStatus } from "./types";

export type Link = "connecting" | "online" | "offline";

export interface LinkState {
	link: Link;
	/** Online but its watch dropped: retrying, still showing what it had. */
	reconnecting: boolean;
	/** When the current outage began: the drop, or the first try for a machine never reached. */
	downSince: number | null;
	/** When an offline machine was last reached, or null if never reached since the page loaded. */
	offlineSince: number | null;
}

/** How long a machine may be unreachable before it shows as offline. */
export const GRACE_MS = 8000;

/** How long a drop may last before anything on screen says so. A restart
 * of dined (every deploy) is over well within it. */
export const QUIET_MS = 3000;

/** A machine not reached yet, first tried at `at`. */
export function initial(at: number): LinkState {
	return { link: "connecting", reconnecting: false, downSince: at, offlineSince: null };
}

export function connected(): LinkState {
	return { link: "online", reconnecting: false, downSince: null, offlineSince: null };
}

/** Its watch ended or a try failed at `at`. */
export function lost(s: LinkState, at: number): LinkState {
	if (s.link === "online") return { ...s, reconnecting: true, downSince: s.downSince ?? at };
	return { ...s, downSince: s.downSince ?? at };
}

/** The state at `now`: offline once the outage has lasted GRACE_MS. */
export function settle(s: LinkState, now: number): LinkState {
	if (s.link === "offline" || s.downSince === null || now - s.downSince < GRACE_MS) return s;
	return { link: "offline", reconnecting: false, downSince: s.downSince, offlineSince: s.link === "online" ? s.downSince : null };
}

/** Its watch is down and has been for long enough to say so. */
export function showsReconnecting(s: LinkState, now: number): boolean {
	return s.reconnecting && s.downSince !== null && now - s.downSince >= QUIET_MS;
}

/** How long to wait before retry number `attempt` (from 0): none for the
 * first, as a restarted dined's socket holds the try until it answers, then
 * doubling from 250 ms up to 10 s, plus up to a fifth more at random. */
export function retryDelay(attempt: number, random: () => number = Math.random): number {
	if (attempt <= 0) return 0;
	const base = Math.min(250 * 2 ** (attempt - 1), 10_000);
	return Math.round(base * (1 + 0.2 * random()));
}

/** What a terminal shows while its stream is not open. A drop it recovers from within the grace never reads as a disconnect.
 * "failed": it stopped retrying; it shows the error, the full log and Retry. */
export type TermNotice = "none" | "connecting" | "reconnecting" | "disconnected" | "failed";

/** Tries in a row whose stream gave nothing before a terminal stops retrying and says why. */
export const MAX_TERM_TRIES = 8;

/** A terminal's run of failed tries. A stream that opens and ends at once
 * (its session is gone) is a failure too: only output proves it healthy,
 * and then it starts again from `termLink()`. */
export interface TermLink {
	failures: number;
	/** When the current outage began: its first failed try. */
	downSince: number | null;
}

export function termLink(): TermLink {
	return { failures: 0, downSince: null };
}

/** A try ended at `at`: it dropped, never opened, or the machine refused it. */
export function termEnded(t: TermLink, at: number): TermLink {
	return { failures: t.failures + 1, downSince: t.downSince ?? at };
}

export function termGaveUp(t: TermLink): boolean {
	return t.failures >= MAX_TERM_TRIES;
}

export function termNotice(t: {
	/** The stream is open now. */
	open: boolean;
	/** It was open before on this screen. */
	opened: boolean;
	machine: LinkState;
	/** When the stream went down, or null while the first try is under way. */
	downSince: number | null;
	now: number;
	/** It stopped retrying (`termGaveUp`). */
	gaveUp?: boolean;
}): TermNotice {
	if (t.open) return "none";
	if (t.gaveUp) return "failed";
	if (t.machine.link === "offline") return "disconnected";
	if (t.downSince !== null && t.now - t.downSince >= GRACE_MS) return "disconnected";
	if (!t.opened) return "connecting";
	return t.downSince === null || t.now - t.downSince < QUIET_MS ? "none" : "reconnecting";
}

/** The code the agent's program ended with: its session's exit frame, or,
 * when no session is left to send one (dined shows a lost session as code
 * -1), the status dined reports. Null while it runs. An ended agent's
 * terminal shows that it ended and never retries. */
export function endedCode(exitFrame: number | null, status: AgentStatus): number | null {
	if (exitFrame !== null) return exitFrame;
	return status.state === "exited" ? status.code : null;
}

/** The headline of an ended agent's or shell's terminal. */
export function exitTitle({ code, stopped, shell }: { code: number; stopped: boolean; shell: boolean }): string {
	const ok = code === 0;
	if (shell) return stopped ? "The shell was closed" : ok ? "The shell closed" : `The shell exited with code ${code}`;
	return stopped ? "The agent was stopped" : ok ? "The agent finished" : `Agent exited (code ${code})`;
}

/** What to show as the agent's last output: nothing when its screen shows
 * it already, else the last line dined saw on its terminal. */
export function lastOutput(screen: string, activity: string | null | undefined): string | null {
	if (screen.trim() !== "") return null;
	return activity?.trim() || null;
}

/** How long a try to re-open a terminal may take, after `failures` tries
 * that failed: 2 s, doubling to 16 s. A dial to a machine whose dined is
 * restarting can hang for the whole QUIC handshake timeout, and the next
 * try reaches the new dined sooner; a slow link still gets long enough. */
export function tryLimit(failures: number): number {
	return 2000 * 2 ** Math.min(failures, 3);
}

/** `opening`, or a rejection once `ms` pass first. What it opens after that
 * is closed, as no one uses it. */
export function within<T extends { close(): unknown }>(opening: Promise<T>, ms: number): Promise<T> {
	return new Promise<T>((resolve, reject) => {
		let late = false;
		const timer = setTimeout(() => {
			late = true;
			reject(new Error(`did not open within ${ms} ms`));
		}, ms);
		opening.then(
			(v) => {
				if (!late) {
					clearTimeout(timer);
					return resolve(v);
				}
				try {
					void Promise.resolve(v.close()).catch(() => {});
				} catch {}
			},
			(e) => {
				clearTimeout(timer);
				if (!late) reject(e);
			},
		);
	});
}
