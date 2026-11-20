// Tells an open tab when its origin serves a newer build. Every dined says
// which web bundle its binary carries when the app connects or reconnects (the
// `build` on a watch's first event, passed on as a "dine:build" event). When
// that is not the bundle running here, the app reads its own page again, and
// once the origin serves another bundle a small notice offers it. The page is
// never reloaded on its own: a deploy restarts dined, the app reconnects to it
// and the person keeps the open agent, its terminal, drafts and scroll. The
// waiting build is taken when they click Reload, or on their next move to
// another screen (as a full load of that screen), unless that would lose edits.
// Only a machine on a higher API level than this page's (dine_proto::API_LEVEL;
// this page's is api-level.json) forces a reload: the notice says so
// first, and the page reloads a few seconds later.
import { isEdit } from "./unsaved.ts";
import own_level from "./api-level.json" with { type: "json" };

/** A build's web bundle: the content hashes in the names of the files its page loads (the app's script and
 * stylesheet, the theme script), sorted and joined. Everything else is reached through these, so any change
 * shows here. crates/dine/build.rs names the bundle the same way. */
export function bundleIn(page: string): string | null {
	const hashes = [...page.matchAll(/(?:src|href)="\/assets\/(?:app|theme)-([A-Za-z0-9]+)\.(?:js|css)"/g)].map((m) => m[1]).sort();
	return hashes.length ? hashes.join(".") : null;
}

/** The bundle this page was loaded with. */
function own(): string | null {
	return bundleIn([...document.querySelectorAll("script[src], link[rel=stylesheet]")].map((e) => `${e.hasAttribute("src") ? "src" : "href"}="${e.getAttribute("src") ?? e.getAttribute("href")}"`).join(" "));
}

/** What to do, given the bundle running here and the one the origin serves now. */
export function verdict(running: string | null, served: string | null): "stay" | "offer" {
	return !running || !served || served === running ? "stay" : "offer";
}

/** The origin may lag dined (a separately hosted app pulls on a timer): look again this often, this many times. */
const RECHECK_MS = 30_000;
const RECHECKS = 20;
/** How long the notice that a reload is needed shows before the page reloads. */
export const FORCE_MS = 10_000;

export interface VersionDeps {
	/** The bundle this page runs. */
	running: string | null;
	/** This page's API level, or null when it cannot tell. */
	api: () => number | null;
	/** The bundle the origin serves now, or null when its page could not be read. */
	served: () => Promise<string | null>;
	/** Edits on screen the person has not sent. */
	unsaved: () => boolean;
	reload: () => void;
	/** A full page load of an address of this app. */
	assign: (url: string) => void;
	/** Runs `f` after `ms`; returns its cancel. */
	later: (f: () => void, ms: number) => () => void;
}

/** The watch over one tab's build. */
export function versionWatch(d: VersionDeps) {
	let checking = false;
	/** The bundle the origin serves that is newer than this page's, once seen. */
	let waiting: string | null = null;
	let dismissed = false;
	/** The highest API level a machine reported with a newer bundle. */
	let level: number | undefined;
	let forced = false;
	let cancel = () => {};
	const listeners = new Set<() => void>();
	/** A machine speaks a higher API level than this page. */
	const behind = () => {
		const own = d.api();
		return level !== undefined && own !== null && level > own;
	};
	const tell = () => {
		for (const l of listeners) l();
	};

	async function check(tries: number) {
		checking = true;
		const now = await d.served();
		checking = false;
		if (verdict(d.running, now) === "offer") {
			if (now !== waiting) dismissed = false;
			waiting = now;
			if (!forced && behind()) {
				forced = true;
				d.later(() => d.reload(), FORCE_MS);
			}
			return tell();
		}
		if (now === d.running && tries < RECHECKS) cancel = d.later(() => void check(tries + 1), RECHECK_MS);
	}

	return {
		/** A dined's report of the bundle it carries and its API level: look at the origin now, whatever was waiting. */
		reported(web: string | undefined, api?: number) {
			if (!d.running || !web || web === d.running) return;
			if (api !== undefined && (level === undefined || api > level)) level = api;
			// The same build already offered needs no new look, unless it must now be forced.
			if (checking || (web === waiting && (forced || !behind()))) return;
			cancel();
			void check(0);
		},
		/** Whether the notice shows: a newer build is waiting and the person has not dismissed it. */
		ready: () => forced || (waiting !== null && !dismissed),
		/** This page cannot work with its machines any more: it reloads `FORCE_MS` after saying so. */
		forced: () => forced,
		listen(l: () => void) {
			listeners.add(l);
			return () => void listeners.delete(l);
		},
		dismiss() {
			dismissed = true;
			tell();
		},
		/** The person asked for the new build. */
		take: () => d.reload(),
		/** A move to another screen at `url`: true when it is made as a full load onto the waiting build. */
		navigate(url: string): boolean {
			if (waiting === null || d.unsaved()) return false;
			d.assign(url);
			return true;
		},
	};
}

type Watch = ReturnType<typeof versionWatch>;
let watch: Watch | null = null;

/** The tab's watch, or one that never offers anything before `watchVersion` (the desktop app carries its own build). */
export const update = {
	ready: () => watch?.ready() ?? false,
	forced: () => watch?.forced() ?? false,
	listen: (l: () => void) => watch?.listen(l) ?? (() => {}),
	dismiss: () => watch?.dismiss(),
	take: () => watch?.take(),
	navigate: (url: string) => watch?.navigate(url) ?? false,
};

/** Forms the person changed and has not sent. */
const edited = new Set<HTMLFormElement>();

/** Edits in a form still on screen, or text being typed into a field. */
function unsaved(): boolean {
	for (const f of edited) if (!f.isConnected) edited.delete(f);
	const a = document.activeElement as HTMLInputElement | HTMLTextAreaElement | null;
	const typing = !!a && (a.matches?.("textarea, input:not([type=checkbox], [type=radio], [type=button], [type=submit])") || a.isContentEditable) && !a.closest("[data-scratch], .term-host") && !!(a.value ?? a.textContent);
	return edited.size > 0 || typing;
}

async function served(): Promise<string | null> {
	try {
		const r = await fetch("/", { cache: "no-store" });
		return r.ok ? bundleIn(await r.text()) : null;
	} catch {
		return null;
	}
}

/** Starts listening: once, at boot, in a browser tab. */
export function watchVersion() {
	const w = versionWatch({
		running: own(),
		api: () => own_level.api,
		served,
		unsaved,
		reload: () => location.reload(),
		assign: (url) => location.assign(url),
		later: (f, ms) => {
			const t = setTimeout(f, ms);
			return () => clearTimeout(t);
		},
	});
	watch = w;
	addEventListener("dine:build", (e) => w.reported((e as CustomEvent<{ web?: string; api?: number }>).detail?.web, (e as CustomEvent<{ api?: number }>).detail?.api));
	const track = (e: Event) => {
		const f = (e.target as HTMLElement).closest?.("form");
		if (f && isEdit(e)) edited.add(f);
	};
	addEventListener("input", track, true);
	addEventListener("change", track, true);
	addEventListener("submit", (e) => void edited.delete(e.target as HTMLFormElement), true);
	addEventListener("reset", (e) => void edited.delete(e.target as HTMLFormElement), true);
}
