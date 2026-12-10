import { test } from "node:test";
import assert from "node:assert/strict";
import { DemoTerm, demoScenario, dialogBox } from "./demo.ts";
import type { Dine, MachineState } from "./dine";

const plain = (s: string) => s.replace(/\x1b\[[0-9;]*m/g, "");

test("the demo's dialog box spans the terminal's columns, like Claude Code's", () => {
	for (const cols of [40, 58, 120]) {
		const lines = plain(dialogBox(cols, ["❯ 1. Yes, run it on staging", "  2. No, show me the SQL first"])).split("\r\n").filter(Boolean);
		assert.equal(lines.length, 4);
		for (const l of lines) assert.equal([...l].length, cols, `${cols} columns: ${l}`);
	}
});

test("a choice longer than the box is cut to fit", () => {
	const lines = plain(dialogBox(20, ["a choice far too long for twenty columns"])).split("\r\n").filter(Boolean);
	for (const l of lines) assert.equal([...l].length, 20);
});

function tab(): Pick<Storage, "getItem" | "setItem"> {
	const m = new Map<string, string>();
	return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v) };
}

test("a tab opened with ?demo stays in the demo after the app moves to an address without it, so a reload keeps it", () => {
	const t = tab();
	assert.equal(demoScenario("?demo=states", t), "states");
	assert.equal(demoScenario("", t), "states");
	assert.equal(demoScenario("?demo=empty", t), "empty");
	assert.equal(demoScenario("", t), "empty");
});

test("a tab never opened with ?demo is not a demo, and storage that throws only loses the memory", () => {
	assert.equal(demoScenario("", tab()), null);
	const blocked = { getItem: () => { throw new Error("blocked"); }, setItem: () => { throw new Error("blocked"); } };
	assert.equal(demoScenario("?demo=agents", blocked), "agents");
	assert.equal(demoScenario("", blocked), null);
});

/** Everything the demo terminal prints until it waits for typing. A read still waiting when drain stops is kept for
 * the next drain, as a terminal's reader would keep it, so what typing echoes is never lost. */
const pending = new WeakMap<DemoTerm, ReturnType<DemoTerm["next"]>>();
async function drain(t: DemoTerm): Promise<string> {
	let out = "";
	for (;;) {
		const read = pending.get(t) ?? t.next();
		pending.set(t, read);
		const next = await Promise.race([read, new Promise<"waiting">((r) => setTimeout(() => r("waiting"), 300))]);
		if (next === "waiting") return out;
		pending.delete(t);
		if (next === undefined) return out;
		out += new TextDecoder().decode(next.data);
	}
}

test("the demo agent waits at Claude Code's input bar, and is back at it after the answer", async () => {
	const t = new DemoTerm(80);
	const before = plain(await drain(t));
	assert.match(before, /─{80}\r\n❯ /);
	assert.match(before, /\? for shortcuts/);
	await t.write(new TextEncoder().encode("yes\r"));
	const after = plain(await drain(t));
	assert.match(after, /> yes/);
	assert.match(after, /❯ [^]*\? for shortcuts/);
	await t.close();
});

test("a long reply wraps inside the input bar, which grows instead of running over its bottom rule", async () => {
	const cols = 40;
	const t = new DemoTerm(cols);
	await drain(t);
	await t.write(new TextEncoder().encode("x".repeat(100)));
	const redraw = plain(await drain(t)).replace(/\x1b\[[0-9;]*[A-Za-z]/g, "").replace(/\r(?!\n)/g, "");
	const lines = redraw.split("\r\n");
	for (const l of lines) assert.ok([...l].length <= cols, `wider than ${cols}: ${l}`);
	assert.equal(lines.filter((l) => /^─+$/.test(l)).length, 2, "one rule above and one below");
	assert.equal(lines.join("").replace(/[^x]/g, "").length, 100, "every typed character is shown");
	assert.match(lines.at(-1) ?? "", /\? for shortcuts/);
	await t.close();
});

test("after the run, each message sent at the input bar gets a reply and the bar comes back", async () => {
	const t = new DemoTerm(80);
	await drain(t);
	await t.write(new TextEncoder().encode("yes\r"));
	await drain(t);
	for (const said of ["do you know if you can do this", "and this too"]) {
		await t.write(new TextEncoder().encode(said + "\r"));
		const out = plain(await drain(t));
		assert.match(out, new RegExp(`> ${said}\\r\\n`));
		assert.match(out, /● /, "the agent answers");
		assert.match(out, /❯ [^]*\? for shortcuts/, "the input bar is back");
	}
	await t.close();
});

test("answering the demo agent's question goes on with the run, as Claude Code would", async () => {
	const t = new DemoTerm(80);
	assert.match(plain(await drain(t)), /Yes, run it on staging/);
	await t.write(new TextEncoder().encode("\r"));
	const after = plain(await drain(t));
	assert.match(after, /staging/);
	assert.match(after, /0004_billing_cents/);
	await t.close();
});

test("typing before the question only echoes, as a prompt would", async () => {
	const t = new DemoTerm(80);
	await t.write(new TextEncoder().encode("hi"));
	const out = plain(await drain(t));
	assert.ok(out.endsWith("hi"), out.slice(-40));
	await t.close();
});

// The demo is the app with a real, current fleet behind it: the landing page, the README and the live demo show it, so
// a machine there must report what a current dined does, or the demo shows blanks the real app never would.
test("every machine of the demo reports its OS, and every online one its CPU, memory, sandbox vitals and resizing, as a current dined does", async () => {
	// &usage=still: the meters hold still, so no timer outlives the test.
	(globalThis as { location?: unknown }).location = { search: "?usage=still" };
	const { startDemo } = await import("./demo.ts");
	const demo = startDemo("agents") as unknown as { states: Map<string, MachineState>; request: Dine["request"] };
	for (const m of demo.states.values()) {
		const name = m.machine.name;
		assert.ok(m.os?.id && m.os.name && m.os.arch, `${name} names its OS`);
		if (m.link !== "online") continue;
		assert.ok((m.usage?.cpu.cores ?? 0) > 0 && (m.usage?.memory.host_total_mib ?? 0) > 0, `${name} reports its CPU and memory`);
		const running = m.workspaces.filter((w) => w.state === "running");
		assert.ok(running.length > 0, `${name} runs a sandbox`);
		for (const w of running) {
			assert.equal(w.resize, true, `${name}: sandbox ${w.id} can be resized`);
			const r = await demo.request(m.machine, { op: "vitals", workspace: w.id });
			assert.equal(r.result, "vitals", `${name}: sandbox ${w.id} reports its vitals (${JSON.stringify(r).slice(0, 80)})`);
		}
	}
});

test("answering the demo agent's question moves it from needs you to working, as a real agent's state does", async () => {
	(globalThis as { location?: unknown }).location = { search: "?usage=still" };
	const { startDemo } = await import("./demo.ts");
	const demo = startDemo("agents") as unknown as { states: Map<string, MachineState>; attach: (m: MachineState["machine"], agent: string, cols: number) => Promise<DemoTerm> };
	const ws = demo.states.get("m-workstation")!;
	const find = () => ws.workspaces.flatMap((w) => w.agents).find((a) => a.id === "a1b2c3d4:0")!;
	assert.equal(find().status.state, "needs_input");
	const t = await demo.attach(ws.machine, "a1b2c3d4:0", 80);
	assert.match(plain(await drain(t)), /Yes, run it on staging/);
	// Typed one key at a time, as a terminal sends them, then Enter.
	for (const ch of "yes, run it on staging") await t.write(new TextEncoder().encode(ch));
	assert.equal(find().status.state, "needs_input", "typing alone answers nothing");
	await t.write(new TextEncoder().encode("\r"));
	assert.equal(find().status.state, "working");
	assert.match(find().activity ?? "", /staging/);
	await t.close();
});

test("dictated words corrected with backspaces at the demo agent's input bar send as corrected", async () => {
	const t = new DemoTerm(80);
	await drain(t);
	await t.write(new TextEncoder().encode("run the tets"));
	await t.write(new TextEncoder().encode("\x7f\x7fsts"));
	assert.match(plain(await drain(t)), /❯ run the tests\r\n/);
	await t.write(new TextEncoder().encode("\r"));
	assert.match(plain(await drain(t)), /> run the tests\r\n/);
	await t.close();
});
