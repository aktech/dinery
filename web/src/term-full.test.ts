import { test } from "node:test";
import assert from "node:assert/strict";
import { fullKey, fullScreen, leavesFull } from "./term-full.ts";

/** A page whose browser may or may not have the Fullscreen API. */
function page(api = true) {
	const log: string[] = [];
	let active = false;
	const classes = new Set<string>();
	const env = {
		root: { classList: { toggle: (c: string, on: boolean) => void (on ? classes.add(c) : classes.delete(c)) } },
		active: () => active,
		...(api
			? {
					request: async () => {
						log.push("request");
						active = true;
					},
					exit: async () => {
						log.push("exit");
						active = false;
					},
					lock: async () => void log.push("lock"),
				}
			: {}),
	};
	return { env, log, classes, browserLeaves: () => void (active = false) };
}

const tick = () => new Promise((r) => setTimeout(r));

test("entering lays the terminal over the whole window and asks the browser for real full screen; leaving undoes both", async () => {
	const p = page();
	const seen: boolean[] = [];
	const f = fullScreen(p.env, (on) => seen.push(on));
	f.enter();
	await tick();
	assert.ok(p.classes.has("term-full"));
	assert.deepEqual(p.log, ["request", "lock"]);
	f.leave();
	await tick();
	assert.equal(p.classes.size, 0);
	assert.deepEqual(p.log, ["request", "lock", "exit"]);
	assert.deepEqual(seen, [true, false]);
});

test("without the Fullscreen API (an iPhone) the window-filling layout alone is the full screen", async () => {
	const p = page(false);
	const f = fullScreen(p.env, () => {});
	f.toggle();
	await tick();
	assert.ok(p.classes.has("term-full"));
	assert.equal(f.on(), true);
	f.toggle();
	assert.equal(p.classes.size, 0);
});

test("the browser leaving full screen by itself (its own Esc) leaves the layout too", async () => {
	const p = page();
	const seen: boolean[] = [];
	const f = fullScreen(p.env, (on) => seen.push(on));
	f.enter();
	await tick();
	p.browserLeaves();
	f.changed();
	assert.equal(f.on(), false);
	assert.equal(p.classes.size, 0);
	assert.deepEqual(p.log, ["request", "lock"]);
	assert.deepEqual(seen, [true, false]);
});

test("a refused request keeps the window-filling layout, and leaving then asks the browser for nothing", async () => {
	const p = page();
	p.env.request = async () => {
		throw new Error("not allowed");
	};
	const f = fullScreen(p.env, () => {});
	f.enter();
	await tick();
	f.changed();
	assert.equal(f.on(), true);
	f.leave();
	assert.deepEqual(p.log, []);
});

const key = (k: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean }> = {}) => ({ type: "keydown", key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });

test("the platform's full screen key toggles it: Ctrl+Cmd+F on a Mac, F11 elsewhere", () => {
	assert.equal(fullKey(key("f", { ctrlKey: true, metaKey: true }), true), true);
	assert.equal(fullKey(key("F", { ctrlKey: true, metaKey: true, shiftKey: true }), true), false);
	assert.equal(fullKey(key("F11"), true), false);
	assert.equal(fullKey(key("F11"), false), true);
	assert.equal(fullKey(key("F11", { ctrlKey: true }), false), false);
	assert.equal(fullKey(key("f", { ctrlKey: true, metaKey: true }), false), false);
});

test("Esc leaves full screen unless the terminal has the keyboard, where it is the agent's (an interrupt, vim)", () => {
	assert.equal(leavesFull(key("Escape"), false), true);
	assert.equal(leavesFull(key("Escape"), true), false);
	assert.equal(leavesFull(key("Escape", { shiftKey: true }), false), false);
	assert.equal(leavesFull(key("Enter"), false), false);
});
