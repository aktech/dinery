// The demo tours: the app on its demo data (?demo=agents) playing one short story by itself, as a person would, with
// real taps on the real controls and a hand drawn on the screen to show each one.
//   fleet: Hosts, one machine's page, the menu.
//   agent: an agent's terminal, a reply typed at its input bar, the run going on, its More menu.
//   start: New agent filled in, the sandbox being set up, then its browser showing the app the agent built.
// `?demo=agents&tour=<name>` plays one once (`&loop=1`: over and over, from a fresh app each time), for recording the
// real app (the iPhone app in the Simulator: -demo "agents&tour=agent"). The landing page's phones play the same
// tours through `window.dineTour` in each phone's app.

import "./demo-tour.css";
import { goTo } from "./link.tsx";
import { formatRoute } from "./route.ts";
import type { View } from "./view";

const TOURS = ["fleet", "agent", "start"] as const;
export type TourName = (typeof TOURS)[number];

/** The tour an address asks for: only on the demo's agents, whose machines and agents the tours walk through. */
export function tourAsked(search: string): { name: TourName; loop: boolean } | null {
	const q = new URLSearchParams(search);
	const name = TOURS.find((t) => t === q.get("tour"));
	if (!name || q.get("demo") !== "agents") return null;
	return { name, loop: q.get("loop") === "1" };
}

const stopped = () => new DOMException("stopped", "AbortError");

/** Waits `ms`; a stopped tour stops waiting at once. */
export const sleep = (ms: number, sig: AbortSignal) =>
	new Promise<void>((ok, no) => {
		if (sig.aborted) return no(stopped());
		const t = setTimeout(ok, ms);
		sig.addEventListener("abort", () => (clearTimeout(t), no(stopped())), { once: true });
	});

/** The first thing `find` returns, once it does: looked for every 16 ms, for up to `ms`. */
export const until = <T>(find: () => T | null | undefined | false, sig: AbortSignal, ms = 9000) =>
	new Promise<T>((ok, no) => {
		const end = performance.now() + ms;
		const look = () => {
			if (sig.aborted) return no(stopped());
			let v: T | null | undefined | false = null;
			try {
				v = find();
			} catch {}
			if (v) return ok(v);
			if (performance.now() > end) return no(new Error(`the tour waited in vain for ${String(find).replace(/\s+/g, " ").slice(0, 120)}`));
			setTimeout(look, 16);
		};
		look();
	});

/** Plays the tour the address asks for, in this app: once, or with loop over and over, each time in a `fresh` app
 * (the page loaded again, so the last time's reply and new agent are gone). A step that never comes ends this time. */
export async function playHere(
	asked: { name: TourName; loop: boolean },
	{ play = (sig: AbortSignal) => playTour(asked.name, sig), fresh, rest = 1500 }: { play?: (sig: AbortSignal) => Promise<void>; fresh: () => void; rest?: number },
) {
	const sig = new AbortController().signal;
	try {
		await play(sig);
	} catch (e) {
		console.warn(`tour ${asked.name}:`, (e as Error).message);
	}
	if (!asked.loop) return;
	await sleep(rest, sig);
	fresh();
}

// The hand that shows each tap, drawn over the whole app; it never takes a tap itself.
const HAND = `<path d="M9 1.8c1.1 0 2 .9 2 2V11.4l.7-.2c1-.3 2 .1 2.4 1l.2.4.6-.2c1-.3 2 .2 2.4 1.1l.1.3.6-.1c1.1-.2 2.1.5 2.3 1.6.4 2.4.3 4.4-.5 6.3l-1.3 3.1c-.4.9-1.3 1.5-2.3 1.5H10.6c-.8 0-1.6-.4-2-1.1L3.9 18c-.6-.9-.3-2.1.6-2.6.8-.5 1.8-.3 2.4.4l.1.1V3.8c0-1.1.9-2 2-2z" fill="#fff" stroke="#111" stroke-width="1.3" stroke-linejoin="round"/><path d="M11 11.6v4.6M14.1 12.8v3.6M17.2 14.3v2.6" fill="none" stroke="#111" stroke-width="1.1" stroke-linecap="round"/>`;
let hand: SVGSVGElement | null = null;
const pointer = () => {
	if (!hand) {
		hand = document.createElementNS("http://www.w3.org/2000/svg", "svg");
		hand.setAttribute("class", "tour-hand");
		hand.setAttribute("viewBox", "0 0 24 28");
		hand.setAttribute("aria-hidden", "true");
		hand.innerHTML = HAND;
	}
	if (!hand.isConnected) document.body.append(hand);
	return hand;
};
const away = () => hand?.classList.remove("on", "down");

const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
// Above zero while the tour itself moves focus or sends a tap: a page holding the app (the landing page) tells these
// from a visitor's own.
let driving = 0;
const driven = <T>(f: () => T): T => {
	driving++;
	try {
		return f();
	} finally {
		driving--;
	}
};
let afterTap: (() => void) | undefined;

const shown = (e: Element | null | undefined): e is HTMLElement => !!e && e.getClientRects().length > 0 && e.getBoundingClientRect().width > 0;
const label = (b: Element) => b.getAttribute("aria-label") || b.textContent!.trim();
/** The control on screen with this name (or, `starts`, one whose name starts with it). */
const named = (name: string, starts?: boolean) =>
	[...document.querySelectorAll("button,a,[role=menuitem],[role=option]")].find((b) => shown(b) && (starts ? label(b).startsWith(name) : label(b) === name));

/** The hand glides to a control (or a point of the screen), presses and lets go: a tap the control takes as any other. */
async function tap(target: Element, sig: AbortSignal, at?: [number, number]) {
	const r = target.getBoundingClientRect();
	const x = at ? at[0] : r.left + Math.min(r.width / 2, 120);
	const y = at ? at[1] : r.top + r.height / 2;
	const h = pointer();
	h.style.setProperty("--x", `${x}px`);
	h.style.setProperty("--y", `${y}px`);
	h.classList.add("on");
	await sleep(still() ? 60 : 640, sig);
	h.classList.add("down");
	const hit = document.elementFromPoint(x, y) ?? target;
	const o = { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, view: window, button: 0 };
	driven(() => {
		hit.dispatchEvent(new PointerEvent("pointerdown", { ...o, pointerType: "mouse", isPrimary: true }));
		hit.dispatchEvent(new MouseEvent("mousedown", o));
	});
	await sleep(120, sig);
	driven(() => {
		hit.dispatchEvent(new PointerEvent("pointerup", { ...o, pointerType: "mouse", isPrimary: true }));
		hit.dispatchEvent(new MouseEvent("mouseup", o));
		hit.dispatchEvent(new MouseEvent("click", o));
	});
	h.classList.remove("down");
	await sleep(90, sig);
	afterTap?.();
}

// A field takes the keys, as a tap on it does; the phone shows no keyboard for it, so the screen stays the app's.
const focusField = (field: HTMLElement) => {
	if (field.dataset.tourMode === undefined) field.dataset.tourMode = field.getAttribute("inputmode") ?? "";
	field.setAttribute("inputmode", "none");
	driven(() => field.focus());
};
/** Whether the terminal's rows show `words`, whether or not they run on to a further line. */
export const says = (rows: Pick<Element, "textContent"> | null | undefined, words: string) => !!rows?.textContent?.replace(/\s+/g, " ").includes(words);
const terminalKeys = (sig: AbortSignal) => until(() => document.querySelector<HTMLTextAreaElement>(".xterm-helper-textarea"), sig);

/** Keys into the terminal, one at a time, as a keyboard sends them. */
async function keys(text: string, sig: AbortSignal) {
	const area = await terminalKeys(sig);
	for (const ch of text) {
		area.dispatchEvent(new InputEvent("input", { bubbles: true, data: ch, inputType: "insertText" }));
		await sleep(ch === " " ? 110 : 70, sig);
	}
}

/** Letters into a text field, one at a time, as typing does. */
async function write(field: HTMLInputElement | HTMLTextAreaElement, text: string, sig: AbortSignal) {
	focusField(field);
	const set = Object.getOwnPropertyDescriptor(field instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype, "value")!.set!;
	for (const ch of text) {
		set.call(field, field.value + ch);
		field.dispatchEvent(new InputEvent("input", { bubbles: true, data: ch, inputType: "insertText" }));
		await sleep(ch === " " ? 90 : 55, sig);
	}
}

/** The fields the tour typed into get their own keyboards back, and lose the focus the tour gave them. */
function release() {
	driven(() => {
		for (const a of document.querySelectorAll<HTMLElement>("[data-tour-mode]")) {
			if (a.dataset.tourMode) a.setAttribute("inputmode", a.dataset.tourMode);
			else a.removeAttribute("inputmode");
			delete a.dataset.tourMode;
		}
		(document.activeElement as HTMLElement | null)?.blur();
	});
}

type Steps = { view: View; ready: string; play(sig: AbortSignal): Promise<void> };

// Each tour keeps to its own screens; no two show the same one, and none shows the agent list.
const STEPS: Record<TourName, Steps> = {
	// The fleet: Hosts with each machine's OS, a machine's own page, the menu.
	fleet: {
		view: { name: "hosts" },
		ready: ".host-card",
		async play(sig) {
			await sleep(1800, sig);
			await tap(await until(() => [...document.querySelectorAll(".host-card")].find((c) => shown(c) && c.textContent!.includes("workstation")), sig), sig);
			await until(() => !document.querySelector(".host-card") && document.body.textContent!.includes("Sandbox"), sig);
			away();
			await sleep(1600, sig);
			const pane =
				[...document.querySelectorAll("*")].find((e) => e.scrollHeight > e.clientHeight + 40 && /(auto|scroll)/.test(getComputedStyle(e).overflowY) && e.clientHeight > 300) ??
				document.scrollingElement!;
			pane.scrollTo({ top: pane.scrollHeight, behavior: still() ? "auto" : "smooth" });
			await sleep(2200, sig);
			pane.scrollTo({ top: 0, behavior: still() ? "auto" : "smooth" });
			await sleep(900, sig);
			await tap(await until(() => named("Open menu"), sig), sig);
			await sleep(1500, sig);
			await tap(await until(() => named("Hosts", true), sig), sig);
			await until(() => document.querySelector(".host-card"), sig);
			away();
			await sleep(1800, sig);
		},
	},
	// One agent's conversation: its question, a reply typed at its input bar, the run going on, its More menu.
	agent: {
		view: { name: "agent", machine: "m-workstation", agent: "a1b2c3d4:0" },
		ready: ".xterm-rows",
		async play(sig) {
			const rows = await until(() => {
				const r = document.querySelector(".xterm-rows");
				return says(r, "Run it against staging") ? r : null;
			}, sig);
			await sleep(2200, sig);
			// A tap on the input bar's prompt line.
			const bar = [...rows.children].filter((r) => r.textContent!.includes("❯")).at(-1) ?? [...rows.children].filter((r) => r.textContent!.trim()).at(-1)!;
			const r = bar.getBoundingClientRect();
			await tap(rows, sig, [70, r.top + r.height / 2]);
			focusField(await terminalKeys(sig));
			await sleep(400, sig);
			await keys("yes, run it on staging", sig);
			await sleep(500, sig);
			const enter = document.querySelector('nav.keys [aria-label="Enter"]');
			if (shown(enter)) await tap(enter, sig);
			else await keys("\r", sig);
			await until(() => says(document.querySelector(".xterm-rows"), "checkout totals match"), sig);
			away();
			release();
			await sleep(2400, sig);
			await tap(await until(() => named("More"), sig), sig);
			away();
			await sleep(2600, sig);
		},
	},
	// Starting work: New agent filled in, the sandbox being set up, then its browser with the app it built.
	start: {
		view: { name: "new" },
		ready: "textarea",
		async play(sig) {
			await sleep(1000, sig);
			const prompt = await until(() => [...document.querySelectorAll("textarea")].find(shown), sig);
			await tap(prompt, sig);
			await write(prompt, "Migrate the billing tables to integer cents", sig);
			await sleep(500, sig);
			const add = named("Add repository", true);
			if (add) await tap(add, sig);
			const search = await until(() => document.querySelector<HTMLInputElement>("input#repo"), sig);
			await tap(search, sig);
			await write(search, "api", sig);
			await sleep(500, sig);
			await tap(
				await until(() => {
					const opts = [...document.querySelectorAll("[role=option]")].filter(shown);
					return opts.find((o) => o.textContent!.includes("api-server")) ?? opts[0];
				}, sig),
				sig,
			);
			await sleep(700, sig);
			release();
			await tap(await until(() => named("Start agent", true), sig), sig);
			away();
			// Setting up the sandbox, step by step; once the agent is there, its sandbox's browser instead of its terminal.
			const path = await until(() => (/\/a\/[^/]+\/[^/]+$/.test(location.pathname) ? location.pathname : null), sig, 20000);
			const [machine, agent] = path.split("/").slice(-2).map(decodeURIComponent);
			goTo({ name: "browser", machine, agent }, { replace: true });
			await sleep(1200, sig);
			const start = await until(() => named("Start the browser"), sig).catch(() => null);
			if (start) await tap(start, sig);
			away();
			await sleep(3600, sig);
		},
	},
};

/** The address of the tour's first screen, for the app to open on (so a recording starts there). */
export const tourPath = (name: TourName) => formatRoute({ view: STEPS[name].view, nav: { kind: "all" }, filter: "all" });

/** Straight to the tour's first screen: no tour passes through the agent list. Asked again until it shows, since the
 * app may not be listening yet when its first frame is up. */
export async function openTour(name: TourName, sig: AbortSignal) {
	const { view, ready } = STEPS[name];
	let asked = -Infinity;
	await until(() => {
		const there = document.querySelector(ready);
		if (!there && performance.now() - asked > 300) {
			asked = performance.now();
			goTo(view, { replace: true });
		}
		return there;
	}, sig, 12000);
}

/** The tour from its first screen to its end; `onTap` runs after each tap (the landing page matches its phone's status
 * bar to the screen). The fields it typed into are left as they were. */
export async function playTour(name: TourName, sig: AbortSignal, onTap?: () => void) {
	afterTap = onTap;
	try {
		await openTour(name, sig);
		await STEPS[name].play(sig);
	} finally {
		away();
		release();
		afterTap = undefined;
	}
}

/** The tours, for a page that holds this app in a frame (the landing page's phones): one source of their steps. */
export function offerTours() {
	(window as unknown as { dineTour: unknown }).dineTour = { open: openTour, play: playTour, driving: () => driving > 0 };
}
