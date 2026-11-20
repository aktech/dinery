// Phone calls agents asked for (`dine call`), as the app lists them: each
// machine keeps its sandboxes' calls, so the list is every machine's
// answer together. What a call shows and which buttons it has.

import type { Call, CallLimits, CallState } from "./types";

/** A call and the machine that keeps (and dials) it. */
export interface KeptCall {
	machine: string;
	call: Call;
}

const LIVE: CallState[] = ["dialing", "ringing", "in_progress"];
const rank = (s: CallState) => (s === "awaiting_approval" ? 0 : LIVE.includes(s) ? 1 : 2);

/** Every machine's calls: waiting for an answer first, then live, then newest first. */
export function mergedCalls(answers: [string, Call[]][]): KeptCall[] {
	return answers
		.flatMap(([machine, list]) => list.map((call) => ({ machine, call })))
		.sort((a, b) => rank(a.call.state) - rank(b.call.state) || b.call.created_ms - a.call.created_ms || (a.call.id < b.call.id ? 1 : -1));
}

export type CallAction = "approve" | "decline" | "hang_up";

/** The buttons a call has for someone who may answer it (`canAct`: not a viewer). */
export function actionsFor(c: Call, canAct: boolean): CallAction[] {
	if (!canAct) return [];
	if (c.state === "awaiting_approval") return ["approve", "decline"];
	if (LIVE.includes(c.state)) return ["hang_up"];
	return [];
}

/** Something is waiting or happening: read the list again soon. */
export function hasLive(list: KeptCall[]): boolean {
	return list.some((k) => rank(k.call.state) < 2);
}

export function stateTone(s: CallState): "needs" | "run" | "bad" | "ok" | "off" {
	if (s === "awaiting_approval") return "needs";
	if (LIVE.includes(s)) return "run";
	if (s === "failed") return "bad";
	if (s === "ended") return "ok";
	return "off";
}

export const STATE_WORDS: Record<CallState, string> = {
	awaiting_approval: "Waiting for your approval",
	declined: "Declined",
	expired: "Expired",
	dialing: "Dialing",
	ringing: "Ringing",
	in_progress: "In progress",
	ended: "Ended",
	failed: "Failed",
};

export function costText(milli: number | undefined): string | null {
	return milli === undefined ? null : `$${(milli / 1000).toFixed(2)}`;
}

export function durationText(start: number, end: number): string {
	const s = Math.max(0, Math.round((end - start) / 1000));
	return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min${s % 60 ? ` ${s % 60} s` : ""}`;
}

/** One line on what came of a call. */
export function outcomeLine(c: Call): string {
	return c.outcome?.summary ?? c.ended_reason ?? STATE_WORDS[c.state];
}

/** What dined would refuse in the limits form (dine_proto::calls::Limits::validate). */
export function limitsProblem(l: CallLimits): string | null {
	if (![l.max_minutes, l.per_day, l.daily_spend_usd].every(Number.isInteger)) return "Use whole numbers.";
	if (l.max_minutes < 1 || l.max_minutes > 15) return "A call lasts 1 to 15 minutes.";
	if (l.per_day < 1 || l.per_day > 50) return "Calls per day must be 1 to 50.";
	if (l.daily_spend_usd < 1 || l.daily_spend_usd > 100) return "The daily spend limit must be $1 to $100.";
	return null;
}
