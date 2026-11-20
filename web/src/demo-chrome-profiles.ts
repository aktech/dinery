// Chrome profiles in the demo: Work (saves what agents change, used twice)
// and Personal (read-only, one cookie locked to the laptop it came from).
// A sign-in needs a sandbox, which the demo does not run.

import type { ChromeProfile, ProfileUse, Request, Response } from "./types";

const DAY = 86_400_000;
let profiles: ChromeProfile[] | null = null;
let uses: ProfileUse[] = [];

function seed() {
	if (profiles) return;
	const now = Date.now();
	profiles = [
		{ id: "p-work", name: "Work", read_only: false, sites: ["github.com", "linear.app", "mail.example.com"], cookies: 41, locked_cookies: 0, size: 182_000, created_ms: now - 9 * DAY, updated_ms: now - 2 * 3_600_000 },
		{ id: "p-personal", name: "Personal", read_only: true, sites: ["news.example.org"], cookies: 12, locked_cookies: 1, size: 64_000, created_ms: now - 30 * DAY, updated_ms: now - 6 * DAY },
	];
	uses = [
		{ profile: "p-work", workspace: "a1", machine: "workstation", agent: "app (claude)", started_by: "alice@example.com", started_ms: now - 2 * 3_600_000, saved: true, ended_ms: now - 3_000_000 },
		{ profile: "p-work", workspace: "a2", machine: "studio", agent: "Sign-in", started_ms: now - 9 * DAY, ended_ms: now - 9 * DAY + 300_000, saved: true },
	];
}

export function demoChromeProfiles(req: Request): Response | null {
	seed();
	switch (req.op) {
		case "chrome_profile_list":
			return { result: "chrome_profiles", profiles: [...profiles!].sort((a, b) => a.name.localeCompare(b.name)), uses };
		case "chrome_profile_set":
			profiles = profiles!.map((p) => (p.name === req.profile ? { ...p, ...(req.rename ? { name: req.rename } : {}), ...(req.read_only !== undefined ? { read_only: req.read_only } : {}) } : p));
			return { result: "ok" };
		case "chrome_profile_remove":
			profiles = profiles!.filter((p) => p.name !== req.profile);
			return { result: "ok" };
		case "chrome_profile_import": {
			const p: ChromeProfile = { id: `p-${Date.now()}`, name: req.name, read_only: false, sites: ["github.com"], cookies: 3, locked_cookies: 3, size: 20_000, created_ms: Date.now(), updated_ms: Date.now() };
			profiles = [...profiles!, p];
			return { result: "chrome_profile_saved", profile: p };
		}
		case "chrome_profile_sign_in":
			return { result: "error", message: "the demo runs no sandboxes, so it cannot open Chrome to sign in" };
		default:
			return null;
	}
}
