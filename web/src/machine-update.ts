import type { Build, UpdateStatus } from "./types";

const short = (b: Build) => (b.commit ? b.commit.slice(0, 10) : "a local build");

function ago(now: number, at: number): string {
	const d = Math.max(0, now - at);
	if (d < 60) return `${d} s`;
	if (d < 3600) return `${Math.floor(d / 60)} min`;
	if (d < 86400) return `${Math.floor(d / 3600)} h`;
	return `${Math.floor(d / 86400)} days`;
}

/** A machine's self-update in its Settings > Machines row: what it runs and follows, then what is happening or last happened. */
export function updateLines(s: UpdateStatus, now: number): string[] {
	const st = s.settings;
	const mode = !st.enabled ? "Updates off" : st.paused ? `Updates paused, ${st.channel} channel` : `Updates on, ${st.channel} channel`;
	const lines = [`${mode}: runs ${short(s.running)}`];
	const last = s.history[0];
	if (s.blocked) lines.push(`Cannot update itself: ${s.blocked}`);
	else if (s.claim && s.claim.until > now) lines.push(`Updating to ${short(s.claim.build)} (${ago(now, s.claim.since)})`);
	else if (s.error) lines.push(`Last check failed: ${s.error}`);
	else if (s.waiting) lines.push(`Now ${s.waiting}`);
	else if (last) lines.push(last.ok ? `${ago(now, last.at)} ago: installed ${short(last.build)}` : `${ago(now, last.at)} ago: ${short(last.build)} failed and was put back: ${last.detail}`);
	return lines;
}
