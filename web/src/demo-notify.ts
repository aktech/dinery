// Notifications in the demo: each machine's bell, and the settings and
// mail server as the machines would keep them.

import type { MachineState } from "./dine";
import type { Channel, EventKind, InboxItem, Notice, NotifyPrefs, NotifySettings, Request, Response, Smtp } from "./types";

/** Each kind and its label; messages go everywhere by default, the rest to the bell. */
const LABELS: [EventKind, string][] = [
	["message", "Messages from your agents"],
	["needs_input", "Agent needs input"],
	["finished", "Agent finished"],
	["agent_failed", "Agent failed"],
	["sandbox_failed", "Sandbox failed"],
	["run_finished", "Scheduled run finished"],
	["run_failed", "Scheduled run failed"],
	["machine_offline", "Machine offline"],
	["machine_back", "Machine back online"],
	["memory_pressure", "Machine low on memory"],
	["disk_low", "Machine low on disk"],
	["github_needs_you", "GitHub: needs you"],
	["connection_expired", "Connection needs reconnecting"],
	["device_added", "Device added"],
];

let prefs: NotifyPrefs = {};
let smtp: Smtp | null = null;
let password = false;
const bells = new Map<string, InboxItem[]>();

function seed(states: MachineState[]) {
	if (bells.size) return;
	const now = Date.now();
	const n = (id: string, kind: EventKind, title: string, text: string, link: string, ago: number, machine: string): Notice => ({ id, kind, at_ms: now - ago * 60_000, machine, title, text, link });
	const [a, b] = states.map((s) => s.machine);
	if (!a) return;
	bells.set(a.id, [
		{ notice: n("n0", "message", "Email digest ready", "3 emails need you today, most urgent first:\n1. The landlord asks to confirm Thursday's visit.", "/agents/inbox-triage/runs/r1", 3, a.name), read: false },
		{ notice: n("n5", "finished", "Fix the flaky login test", "Agent a1b2c3d4:1.", `/a/${a.id}/a1b2c3d4:1`, 12, a.name), read: false },
		{ notice: n("n6", "finished", "Bump the API client", "Agent a1b2c3d4:2.", `/a/${a.id}/a1b2c3d4:2`, 25, a.name), read: false },
		{ notice: n("n1", "needs_input", "api-server", "Run the migration against staging now?", `/a/${a.id}/a1b2c3d4:0`, 6, a.name), read: false },
		{ notice: n("n4", "github_needs_you", "acme/web#91 Cache product thumbnails at the edge", "Your review is requested.", "/github/pr/acme/web/91", 40, a.name), read: false },
		{ notice: n("n3", "run_finished", "Morning test run", "Ran 214 tests: 213 passed, 1 failed.", "/schedules/demo0001", 180, a.name), read: true },
	]);
	if (b) bells.set(b.id, [{ notice: n("n2", "needs_input", "ios-app", "Allow Bash(xcodebuild test)?", `/a/${b.id}/a3b4c5d6:0`, 2, b.name), read: false }]);
	smtp = { host: "smtp.example.com", port: 587, security: "start_tls", username: "dine@example.com", from: "dine@example.com", machine: a.id };
	password = true;
}

function settings(m: string): NotifySettings {
	return {
		subject: "alice@example.com",
		address: "alice@example.com",
		address_editable: false,
		events: LABELS.map(([kind, label]) => ({ kind, label, channels: prefs.events?.[kind] ?? (kind === "message" ? (["email", "in_app", "push"] as Channel[]) : ["in_app"]) })),
		smtp,
		password_here: password && smtp?.machine === m,
		smtp_editable: true,
	};
}

export function demoNotify(req: Request, m: string, states: MachineState[]): Response | null {
	seed(states);
	switch (req.op) {
		case "notify_get":
			return { result: "notify", settings: settings(m) };
		case "notify_set":
			prefs = req.prefs;
			return { result: "notify", settings: settings(m) };
		case "smtp_set":
			if (req.smtp && req.smtp.username && !req.password && !(password && smtp?.machine === m)) return { result: "error", message: "enter the password too: it is kept on that machine only, which sends the email" };
			smtp = req.smtp ? { ...req.smtp, machine: m } : null;
			password = !!req.smtp && (!!req.password || password);
			return { result: "notify", settings: settings(m) };
		case "smtp_test":
			return smtp?.machine === m ? { result: "ok" } : { result: "error", message: "ask the machine that sends the email" };
		case "inbox":
			return { result: "inbox", items: bells.get(m) ?? [] };
		case "inbox_read":
			for (const i of bells.get(m) ?? []) if (!req.ids.length || req.ids.includes(i.notice.id)) i.read = true;
			return { result: "ok" };
		default:
			return null;
	}
}
