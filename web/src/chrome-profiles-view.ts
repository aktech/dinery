// What Browser profiles and the Browser field show, and the archive the
// app builds when a person imports a Chrome profile folder. dined reads and
// checks every archive again (crates/dine/src/chrome_profile.rs).

import type { ChromeProfile, Network, ProfileUse } from "./types";

/** The sites of a profile that `net` keeps a sandbox from, as dine_proto::browser::blocked_sites decides. */
export function blockedSites(sites: string[], net: Network): string[] {
	const covers = (rule: string, site: string) => (rule.startsWith("*.") ? site.endsWith(rule.slice(1)) : rule.toLowerCase() === site);
	return sites.filter((s) => (net.allowlist ? !net.allow.some((r) => covers(r, s)) : net.deny.some((r) => covers(r, s))));
}

/** Chrome's own lock and log files in local storage: not sign-ins. */
const SKIPPED = new Set(["LOCK", "LOG", "LOG.old"]);

/**
 * The files of one Chrome profile in a chosen folder (paths as the browser
 * gives them, from the folder chosen), each with its path in the archive.
 * The folder may be Chrome's user-data folder (its Default profile is
 * taken) or one profile's own folder.
 */
export function profileFiles(paths: string[]): { files: [string, string][] } | { error: string } {
	// Each profile in the folder: where its Cookies database is.
	const roots = paths.filter((p) => p.endsWith("/Cookies")).map((p) => p.slice(0, -"Cookies".length));
	const root = roots.length === 1 ? roots[0] : roots.find((r) => r.endsWith("/Default/") || r === "Default/");
	if (!roots.length) return { error: "That folder has no Cookies file. Choose your Chrome profile folder: the one that holds Default, or Default itself." };
	if (root === undefined) return { error: "That folder holds several Chrome profiles. Choose one profile's own folder, such as Profile 1." };
	const files: [string, string][] = [];
	for (const p of paths) {
		if (!p.startsWith(root)) continue;
		const rest = p.slice(root.length);
		const base = rest.split("/").pop() ?? "";
		if (rest === "Cookies" || (rest.startsWith("Local Storage/") && !SKIPPED.has(base))) files.push([p, `Default/${rest}`]);
	}
	return { files };
}

/** A plain ustar archive of `files`. */
export function tar(files: { path: string; data: Uint8Array }[]): Uint8Array {
	const enc = new TextEncoder();
	const size = files.reduce((n, f) => n + 512 + Math.ceil(f.data.length / 512) * 512, 1024);
	const out = new Uint8Array(size);
	let at = 0;
	const put = (h: Uint8Array, off: number, s: string) => h.set(enc.encode(s), off);
	for (const f of files) {
		const h = out.subarray(at, at + 512);
		const name = enc.encode(f.path);
		if (name.length > 100) {
			const cut = f.path.lastIndexOf("/");
			put(h, 0, f.path.slice(cut + 1));
			put(h, 345, f.path.slice(0, cut));
		} else h.set(name, 0);
		put(h, 100, "0000600\0");
		put(h, 108, "0000000\0");
		put(h, 116, "0000000\0");
		put(h, 124, f.data.length.toString(8).padStart(11, "0") + "\0");
		put(h, 136, "00000000000\0");
		put(h, 156, "0");
		put(h, 257, "ustar\0");
		put(h, 263, "00");
		put(h, 148, "        ");
		const sum = h.reduce((s, b) => s + b, 0);
		put(h, 148, sum.toString(8).padStart(6, "0") + "\0 ");
		out.set(f.data, at + 512);
		at += 512 + Math.ceil(f.data.length / 512) * 512;
	}
	return out;
}

/** A profile's sites in a line: the first three, then how many more. */
export function sitesLine(sites: string[]): string {
	if (!sites.length) return "Not signed in anywhere yet";
	if (sites.length <= 3) return sites.join(", ");
	return `${sites.slice(0, 3).join(", ")} and ${sites.length - 3} more`;
}

/** The newest use of profile `id` (uses come newest first). */
export function lastUse(uses: ProfileUse[], id: string): ProfileUse | undefined {
	return uses.find((u) => u.profile === id);
}

/** What saving or importing a profile says. */
export function savedLine(p: ChromeProfile): string {
	if (!p.sites.length && !p.locked_cookies) return `${p.name} saved, but it holds no sign-in yet: sign in to a site, then Update it`;
	const signed = p.sites.length ? `signed in to ${sitesLine(p.sites)}` : "signed in nowhere a sandbox can use";
	const locked = p.locked_cookies ? `. ${p.locked_cookies} of ${p.cookies} cookies are locked to the computer they came from` : "";
	return `${p.name} saved, ${signed}${locked}`;
}

/** The profiles chosen for an agent once `name` is turned on or off: a new one goes last, after the first (the one its browser tools drive). */
export function pickProfile(chosen: string[], name: string, on: boolean): string[] {
	if (!on) return chosen.filter((n) => n !== name);
	return chosen.includes(name) ? chosen : [...chosen, name];
}

/** The Browser field's summary of the profiles chosen. */
export function browserSummary(chosen: string[]): string {
	if (!chosen.length) return "No Chrome profile";
	const names = chosen.length === 1 ? chosen[0] : `${chosen.slice(0, -1).join(", ")} and ${chosen[chosen.length - 1]}`;
	return `Signed in as ${names}`;
}

/** Of the profiles chosen, those the person no longer has (once `mine` is known), and each other one's sites that `net` blocks. */
export function browserIssues(chosen: string[], mine: ChromeProfile[] | null, net: Network | null): { missing: string[]; blocked: { name: string; sites: string[] }[] } {
	if (!mine) return { missing: [], blocked: [] };
	const missing = chosen.filter((n) => !mine.some((p) => p.name === n));
	const blocked = net
		? chosen.flatMap((n) => {
				const p = mine.find((p) => p.name === n);
				const sites = p ? blockedSites(p.sites, net) : [];
				return sites.length ? [{ name: n, sites }] : [];
			})
		: [];
	return { missing, blocked };
}
