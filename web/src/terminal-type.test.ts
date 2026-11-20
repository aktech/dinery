import { test } from "node:test";
import assert from "node:assert/strict";
import { cellFontSize, fitSize, DEFAULT_TYPE, fontFaces, fontStack, readType, resetSize, sizeKey, stepSize, typeApplier, typeControl, type TermType } from "./terminal-type.ts";

function memory(seed: Record<string, string> = {}) {
	const m = new Map(Object.entries(seed));
	return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k), m };
}
const blocked = {
	getItem: (): string | null => {
		throw new Error("blocked");
	},
	setItem: () => {
		throw new Error("blocked");
	},
	removeItem: () => {
		throw new Error("blocked");
	},
};

const fira: TermType = { font: "fira-code", size: 16, line_height_pct: 120, ligatures: true };
const plex: TermType = { font: "ibm-plex-mono", size: 12, line_height_pct: 100, ligatures: false };

test("what the server or storage holds is read safely: bad parts take the default, out of range values are clamped", () => {
	assert.equal(readType(null), null);
	assert.equal(readType("x"), null);
	assert.deepEqual(readType(fira), fira);
	assert.deepEqual(readType({ font: "comic-sans", size: 99, line_height_pct: 20, ligatures: "yes" }), { ...DEFAULT_TYPE, size: 24, line_height_pct: 100 });
	assert.deepEqual(readType({ ...fira, size: 15.6 }), { ...fira, size: 16 });
});

test("a person who never chose draws terminals in Fira Code, the app's own code font, with ligatures", () => {
	const t = typeControl(memory()).get();
	assert.equal(t.font, "fira-code");
	assert.equal(t.ligatures, true);
	assert.match(fontStack(t.font), /^'Fira Code', /);
});

test("the account's choice is cached on the device, so the next load has it before any machine answers", () => {
	const store = memory();
	const a = typeControl(store);
	assert.deepEqual(a.get(), DEFAULT_TYPE);
	a.setAccount(fira);
	const b = typeControl(store);
	assert.deepEqual(b.get(), fira);
	assert.deepEqual(b.account(), fira);
});

test("the server's copy replaces the cache when it loads, and a server with none means the default", () => {
	const store = memory();
	typeControl(store).setAccount(fira);
	const c = typeControl(store);
	c.adopt(plex);
	assert.deepEqual(c.get(), plex);
	assert.deepEqual(typeControl(store).get(), plex);
	c.adopt(undefined);
	assert.deepEqual(typeControl(store).get(), DEFAULT_TYPE);
});

test("a change made on this device before the server answers is not undone by the older server copy", () => {
	const c = typeControl(memory());
	c.setAccount(fira);
	c.adopt(plex);
	assert.deepEqual(c.get(), fira);
});

test("a device override wins over the account on this device only, and clearing it goes back to the account", () => {
	const store = memory();
	const c = typeControl(store);
	c.setAccount(fira);
	c.setDevice(plex);
	assert.deepEqual(c.get(), plex);
	assert.deepEqual(c.account(), fira);
	assert.deepEqual(typeControl(store).get(), plex);
	assert.deepEqual(typeControl(memory({ "dine.terminal": JSON.stringify(fira) })).get(), fira, "another device without the override");
	c.setDevice(null);
	assert.deepEqual(c.get(), fira);
	assert.equal(typeControl(store).device(), null);
});

test("subscribers hear every change that alters what the terminals show", () => {
	const c = typeControl(memory());
	let heard = 0;
	const off = c.subscribe(() => heard++);
	c.setAccount(fira);
	c.setDevice(plex);
	c.setDevice(null);
	off();
	c.setAccount(plex);
	assert.equal(heard, 3);
});

test("blocked or corrupt storage still gives a working control", () => {
	const c = typeControl(blocked);
	c.setAccount(fira);
	assert.deepEqual(c.get(), fira);
	assert.deepEqual(typeControl(memory({ "dine.terminal": "{not json" })).get(), DEFAULT_TYPE);
});

test("the font size is moved to the nearest size whose cells are whole pixels wide", () => {
	// Cascadia's advance is 1200/2048 em: 14 px gives 8.2 px cells, so 8 px cells at 13.65 px.
	assert.equal(cellFontSize(14, 1200 / 2048), 8 / (1200 / 2048));
	assert.equal(cellFontSize(15, 0.6), 15);
	assert.equal(cellFontSize(13, 0.6), 8 / 0.6);
	// An advance that cannot be measured leaves the size as chosen.
	assert.equal(cellFontSize(13, 0), 13);
	assert.equal(cellFontSize(13, NaN), 13);
});

test("each font is asked for by its own family, with Cascadia's box drawing cut first; system monospace loads nothing", () => {
	assert.match(fontStack("fira-code"), /^'Fira Code', /);
	assert.match(fontStack("cascadia-code"), /^'Cascadia Box', 'Cascadia Code', /);
	assert.deepEqual(fontFaces("system"), []);
	assert.ok(fontFaces("jetbrains-mono").every((f) => f.includes("'JetBrains Mono'")));
	assert.ok(fontFaces("jetbrains-mono").some((f) => f.startsWith("600 ")), "the bold weight too");
});

/** A terminal and the browser around it, recording the order things happen in. */
function rig() {
	const log: string[] = [];
	const loads: { faces: string[]; done: () => void }[] = [];
	const term = { options: {} as Record<string, unknown> };
	const apply = typeApplier(term, {
		load: (faces) => new Promise<void>((done) => loads.push({ faces, done: () => (log.push(`loaded ${faces[0]}`), done()) })),
		advance: () => 0.6,
		ligatures: (on) => log.push(`ligatures ${on}`),
		refit: () => log.push(`refit ${term.options.fontFamily} ${term.options.fontSize} ${term.options.lineHeight}`),
	});
	return { log, loads, term, apply };
}

test("a new font is applied only once it has loaded, and the terminal is refit after", async () => {
	const { log, loads, term, apply } = rig();
	const done = apply(fira);
	await Promise.resolve();
	assert.deepEqual(term.options, {}, "nothing changes while the font loads");
	loads[0].done();
	await done;
	assert.equal(term.options.fontFamily, fontStack("fira-code"));
	// 16 px at 0.6 em is 9.6 px cells: 10 px cells.
	assert.equal(term.options.fontSize, 10 / 0.6);
	assert.equal(term.options.lineHeight, 1.2);
	assert.deepEqual(log, [`loaded ${fontFaces("fira-code")[0]}`, "ligatures true", `refit ${fontStack("fira-code")} ${10 / 0.6} 1.2`]);
});

test("when choices come faster than fonts load, only the latest is applied", async () => {
	const { log, loads, term, apply } = rig();
	const first = apply(fira);
	const second = apply(plex);
	await Promise.resolve();
	loads[1].done();
	await second;
	loads[0].done();
	await first;
	assert.equal(term.options.fontFamily, fontStack("ibm-plex-mono"));
	assert.equal(log.filter((l) => l.startsWith("refit")).length, 1);
});

test("a font that fails to load still applies, falling back to the stack's next font", async () => {
	const term = { options: {} as Record<string, unknown> };
	let refits = 0;
	await typeApplier(term, { load: () => Promise.reject(new Error("offline")), advance: () => 0.6, ligatures: () => {}, refit: () => refits++ })(fira);
	assert.equal(term.options.fontFamily, fontStack("fira-code"));
	assert.equal(refits, 1);
});

test("a change saved by another tab reaches this one's terminals when it reads storage again", () => {
	const store = memory();
	const here = typeControl(store);
	const there = typeControl(store);
	let heard = 0;
	here.subscribe(() => heard++);
	there.setAccount(fira);
	there.setDevice(plex);
	here.reload();
	assert.deepEqual(here.get(), plex);
	assert.deepEqual(here.account(), fira);
	assert.equal(heard, 1);
	here.reload();
	assert.equal(heard, 1, "nothing new, nothing heard");
});

test("a size step changes this device's size only, within the limits, and keeps the account's choice for other devices", () => {
	const store = memory();
	const c = typeControl(store);
	c.setAccount(fira);
	stepSize(c, 1);
	assert.equal(c.get().size, 17);
	assert.deepEqual(c.account(), fira);
	assert.deepEqual(c.get(), { ...fira, size: 17 });
	assert.equal(typeControl(store).get().size, 17);
	for (let i = 0; i < 30; i++) stepSize(c, 1);
	assert.equal(c.get().size, 24);
	for (let i = 0; i < 30; i++) stepSize(c, -1);
	assert.equal(c.get().size, 10);
});

test("resetting the size goes back to the account's size, and drops a device choice that then matches the account", () => {
	const c = typeControl(memory());
	c.setAccount(fira);
	stepSize(c, 2);
	resetSize(c);
	assert.equal(c.device(), null);
	assert.deepEqual(c.get(), fira);
	// A device that keeps its own font keeps it; only the size goes back.
	c.setDevice({ ...plex, size: 20 });
	resetSize(c);
	assert.deepEqual(c.get(), { ...plex, size: 16 });
});

const key = (k: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean }> = {}) => ({ type: "keydown", key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });

test("Cmd or Ctrl with + (or =), - and 0 step the text size and reset it; anything else is the agent's", () => {
	assert.equal(sizeKey(key("=", { metaKey: true })), 1);
	assert.equal(sizeKey(key("+", { ctrlKey: true, shiftKey: true })), 1);
	assert.equal(sizeKey(key("-", { ctrlKey: true })), -1);
	assert.equal(sizeKey(key("_", { metaKey: true, shiftKey: true })), -1);
	assert.equal(sizeKey(key("0", { metaKey: true })), 0);
	assert.equal(sizeKey(key("-")), null);
	assert.equal(sizeKey(key("=", { metaKey: true, altKey: true })), null);
	assert.equal(sizeKey(key("c", { ctrlKey: true })), null);
	assert.equal(sizeKey({ ...key("=", { metaKey: true }), type: "keyup" }), null);
});

test("on a phone the size is the largest whose whole-pixel cells fit at least 50 columns across the terminal", () => {
	// 380 px wide: 7 px cells give 54 columns, 8 px cells only 47.
	assert.equal(fitSize(380, 0.6, 50), 7 / 0.6);
	assert.ok(Math.floor(380 / Math.round(fitSize(380, 0.6, 50) * 0.6)) >= 50);
	// Too narrow for 50 columns at a legible size: the smallest size, and fewer columns.
	assert.equal(fitSize(200, 0.6, 50), 10);
	assert.equal(fitSize(380, 0, 50), null, "an advance that cannot be measured fits nothing");
});

test("a phone's fit shrinks the account's size on this device only; it never grows it", () => {
	const c = typeControl(memory());
	c.setAccount(fira);
	c.setFit(7 / 0.6);
	assert.equal(c.get().size, 7 / 0.6);
	assert.deepEqual(c.account(), fira);
	c.setFit(20);
	assert.equal(c.get().size, 16, "a fit above the chosen size leaves it");
	c.setFit(null);
	assert.deepEqual(c.get(), fira);
});

test("on a phone, steps go from the fitted size, a step back to the account's size is kept, and reset returns to the fit", () => {
	const store = memory();
	const c = typeControl(store);
	c.setAccount(fira);
	c.setFit(11.7);
	stepSize(c, 1);
	assert.equal(c.get().size, 13);
	stepSize(c, 1);
	stepSize(c, 1);
	assert.equal(c.get().size, 15);
	stepSize(c, 1);
	assert.equal(c.get().size, 16, "the account's own size is a choice on this device, not a snap back to the fit");
	assert.equal(typeControl(store).get().size, 16, "kept for the next visit");
	resetSize(c);
	assert.equal(c.device(), null);
	assert.equal(c.get().size, 11.7);
});

test("a fit change tells the terminals, and the same fit again tells nothing", () => {
	const c = typeControl(memory());
	let heard = 0;
	c.subscribe(() => heard++);
	c.setFit(11);
	c.setFit(11);
	assert.equal(heard, 1);
});
