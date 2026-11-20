// The ports an agent's sandbox serves, as the agent screen lists them.

import type { PreviewPath, WorkspaceInfo } from "./types";

export interface PortEntry {
	port: number;
	/** The page's own title, or null when it has none or is not a page. */
	title: string | null;
	/** "unknown" on machines too old to say what a port serves. */
	kind: "http" | "other" | "unknown";
	/** Whether it opens as a web page. */
	openable: boolean;
}

/** Web pages first, then ports that are not pages, each in port order. The sandbox browser's own port is left out. */
export function portEntries(w: WorkspaceInfo): PortEntry[] {
	const info = new Map((w.port_info ?? []).map((p) => [p.port, p]));
	return w.ports
		.filter((p) => p !== w.browser_port)
		.map((port): PortEntry => {
			const i = info.get(port);
			const kind = i?.kind ?? "unknown";
			return { port, title: i?.title?.trim() || null, kind, openable: kind !== "other" };
		})
		.sort(byPlace);
}

/** The port's address inside the sandbox, as the sandbox's Chrome opens it. */
export const sandboxUrl = (port: number) => `http://localhost:${port}/`;

/** The command that forwards a port that is not a web page to a local port on its machine. */
export const forwardCommand = (workspace: string, port: number) => `dine open ${workspace} ${port} --no-browser`;

/**
 * What the ports list says about how pages open: nothing when the app has
 * its own preview origin; else what the machine said (`path`), with the
 * home network wording for machines too old to say.
 */
export function previewNote(previewOrigin: string, machine: string, path: PreviewPath | undefined): string | null {
	if (previewOrigin) return null;
	switch (path?.path) {
		case "domain":
			return `Pages open in your browser at their own HTTPS address under ${path.domain}.`;
		case "unavailable":
			return `Pages cannot open from ${machine}: it has no preview domain or home network address.`;
		default:
			return `Pages load only on ${machine}'s network or tailnet. Each tap makes a one-time link; if a page says it expired, tap again.`;
	}
}

/** Whether pages of a machine load from its home network address. */
export const onLan = (previewOrigin: string, path: PreviewPath | undefined) => !previewOrigin && (path === undefined || path.path === "lan");

/**
 * What to say when a port did not open, with advice that fits the cause: a
 * server that did not answer is the sandbox's, a machine that cannot be
 * reached is the network's (the home network when there is no preview
 * domain, `lan`), and anything else is worth another tap.
 */
export function portFailure(port: number, message: string, { lan, machine }: { lan: boolean; machine: string }): string {
	// The port is named once, even when the message names it again.
	const said = `Port ${port} did not open: ${message.replace(new RegExp(` on port ${port}\\b`, "i"), "").replace(/\.$/, "")}.`;
	if (/nothing answered|not listening|refused/i.test(message)) return `${said} The server in the sandbox stopped or has not started yet.`;
	if (/reach|timed? ?out|offline|network|failed to fetch/i.test(message)) return `${said} ${lan ? `Join ${machine}'s network or tailnet and tap again.` : "Check this device's connection and tap again."}`;
	return `${said} Tap again to retry.`;
}

/** How long a port that just opened is marked new. */
export const NEW_MS = 10_000;
/** How long a port that closed stays listed as closed. */
export const CLOSED_MS = 5_000;

export interface TrackedPort extends PortEntry {
	/** When it opened, or null when it was already open at the first look. */
	since: number | null;
	/** When it stopped listening, while it is still shown as closed. */
	closedAt: number | null;
	state: "open" | "new" | "closed";
}

/**
 * The ports to show at `at`, given what was shown before (null at the first
 * look, when nothing counts as new) and what the sandbox serves now.
 */
export function trackPorts(prev: TrackedPort[] | null, now: PortEntry[], at: number): TrackedPort[] {
	const before = new Map((prev ?? []).map((p) => [p.port, p]));
	const open = new Set(now.map((e) => e.port));
	const live = now.map((e): TrackedPort => {
		const was = before.get(e.port);
		const since = prev === null ? null : was && was.state !== "closed" ? was.since : at;
		return { ...e, since, closedAt: null, state: since !== null && at - since < NEW_MS ? "new" : "open" };
	});
	const closed = (prev ?? [])
		.filter((p) => !open.has(p.port))
		.map((p): TrackedPort => ({ ...p, closedAt: p.closedAt ?? at, state: "closed" }))
		.filter((p) => at - p.closedAt! < CLOSED_MS);
	return [...live, ...closed].sort(byPlace);
}

/** What opened at `at`, said once for screen readers, or null when nothing did. */
export function portNews(ports: TrackedPort[], at: number): string | null {
	const fresh = ports.filter((p) => p.since === at && p.state === "new");
	if (fresh.length === 0) return null;
	if (fresh.length === 1) return `Port ${fresh[0].port} opened${fresh[0].title ? `: ${fresh[0].title}` : ""}`;
	const nums = fresh.map((p) => p.port);
	return `Ports ${nums.slice(0, -1).join(", ")} and ${nums[nums.length - 1]} opened`;
}

/** Milliseconds until `trackPorts` would show these ports differently with nothing else changed, or null. */
export function nextPortChange(ports: TrackedPort[], at: number): number | null {
	const due = ports.flatMap((p) => (p.state === "new" ? [p.since! + NEW_MS - at] : p.state === "closed" ? [p.closedAt! + CLOSED_MS - at] : []));
	return due.length ? Math.max(0, Math.min(...due)) : null;
}

function byPlace(a: PortEntry, b: PortEntry): number {
	return Number(!a.openable) - Number(!b.openable) || a.port - b.port;
}
