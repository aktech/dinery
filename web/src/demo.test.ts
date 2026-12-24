import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DemoTerm, demoScenario, dialogBox } from "./demo.ts";
import type { DemoModel } from "./demo-llm.ts";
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

// The empty scenario is a first run: every section's list has nothing yet, so each section's empty page shows.
test("the empty demo has nothing yet in any section", async () => {
	(globalThis as { location?: unknown }).location = { search: "?usage=still" };
	const { startDemo } = await import("./demo.ts");
	const demo = startDemo("empty") as unknown as { states: Map<string, MachineState>; request: Dine["request"] };
	const m = [...demo.states.values()][0].machine;
	const lists: [Parameters<Dine["request"]>[1], string, string][] = [
		[{ op: "agent_def_list" }, "agent_defs", "defs"],
		[{ op: "schedule_list" }, "schedules", "schedules"],
		[{ op: "artifact_list" }, "artifacts", "artifacts"],
		[{ op: "transcript_list" }, "transcripts", "transcripts"],
		[{ op: "call_list" }, "calls", "calls"],
		[{ op: "approval_list" }, "approvals", "approvals"],
		[{ op: "github_feed" }, "github_feed", "accounts"],
	];
	for (const [req, result, key] of lists) {
		const r = (await demo.request(m, req)) as unknown as Record<string, unknown>;
		assert.equal(r.result, result, req.op);
		assert.deepEqual(r[key], [], `${req.op} lists nothing`);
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

/** A stand-in for the in-browser model: loads at once and streams `reply` word by word. It keeps what it was asked. */
function fakeModel(reply: string | ((asked: number) => string) = "Halfway through moving billing to integer cents.") {
	const asked: { role: string; content: string }[][] = [];
	const model: DemoModel = {
		async load(progress) {
			progress(120e6, 300e6);
		},
		async generate(messages, text) {
			asked.push(messages);
			const r = typeof reply === "string" ? reply : reply(asked.length);
			for (const piece of r.split(/(?<= )/)) text(piece);
		},
	};
	return { model, asked };
}

test("a question at the input bar is answered by the model, streamed after Claude Code's bullet, and the bar comes back", async () => {
	const { model } = fakeModel();
	const t = new DemoTerm(80, null, () => {}, model);
	await drain(t);
	await t.write(new TextEncoder().encode("what are you working on?\r"));
	const out = plain(await drain(t));
	assert.match(out, /> what are you working on\?\r\n/);
	assert.match(out, /● Halfway through moving billing to integer cents\./);
	assert.doesNotMatch(out, /make migrate/, "a question does not answer the run's question");
	assert.match(out, /❯ [^]*\? for shortcuts/, "the input bar is back");
	await t.close();
});

test("the model's reply wraps at word breaks to the terminal's width, each further line indented under the bullet", async () => {
	const cols = 40;
	const reply = "The migration stores every amount as integer cents, so totals never drift by a fraction of a cent.\nThe tests pass.";
	const t = new DemoTerm(cols, null, () => {}, fakeModel(reply).model);
	await drain(t);
	await t.write(new TextEncoder().encode("why cents?\r"));
	const out = plain(await drain(t)).replace(/\x1b\[[0-9;]*[A-Za-z]/g, "");
	const said = out.slice(out.indexOf("● "), out.indexOf("─"));
	const lines = said.split("\r\n").filter(Boolean);
	assert.ok(lines.length > 3, said);
	for (const l of lines) assert.ok([...l].length <= cols, `wider than ${cols}: ${l}`);
	assert.match(lines[0], /^● The migration/);
	for (const l of lines.slice(1)) assert.match(l, /^  \S/, `indented under the bullet: ${l}`);
	assert.equal(lines.map((l) => l.slice(2)).join(" "), reply.replace("\n", " "), "every word, in order, none cut");
	await t.close();
});

test("the model is told who it is and what came before: the demo agent on api-server, then the visitor's turns", async () => {
	const { model, asked } = fakeModel((n) => (n === 1 ? "Moving billing to cents." : "Yes."));
	const t = new DemoTerm(80, null, () => {}, model);
	await drain(t);
	await t.write(new TextEncoder().encode("what are you doing?\r"));
	await drain(t);
	await t.write(new TextEncoder().encode("is it done?\r"));
	await drain(t);
	const [system, ...turns] = asked[1];
	assert.equal(system.role, "system");
	assert.match(system.content, /acme\/api-server/);
	assert.match(system.content, /integer cents/);
	assert.match(system.content, /never claim/i, "it is told not to claim what it did not do");
	assert.deepEqual(turns, [
		{ role: "user", content: "what are you doing?" },
		{ role: "assistant", content: "Moving billing to cents." },
		{ role: "user", content: "is it done?" },
	]);
	await t.close();
});

test("a long chat sends the model only its last few turns, so replies stay quick on a small model", async () => {
	const { model, asked } = fakeModel("Ok.");
	const t = new DemoTerm(80, null, () => {}, model);
	await drain(t);
	for (let i = 1; i <= 8; i++) {
		await t.write(new TextEncoder().encode(`question ${i}\r`));
		await drain(t);
	}
	const last = asked.at(-1)!;
	assert.equal(last[0].role, "system");
	assert.ok(last.length <= 7, `${last.length} messages`);
	assert.deepEqual(last.at(-1), { role: "user", content: "question 8" });
	assert.equal(last[1].role, "user", "the history starts at a visitor's turn");
	await t.close();
});

test("the first message shows the model's download in the terminal, in dine's words; later ones go straight to the answer", async () => {
	const t = new DemoTerm(80, null, () => {}, fakeModel("Hello.").model);
	await drain(t);
	await t.write(new TextEncoder().encode("hi\r"));
	const first = plain(await drain(t));
	assert.match(first, /Loading a small model in your browser, 120 MB of 300 MB/);
	// The progress line is wiped before the answer takes its place.
	assert.match(first, /300 MB[^]*\x1b\[2K[^]*● Hello\./);
	await t.write(new TextEncoder().encode("again\r"));
	assert.doesNotMatch(plain(await drain(t)), /Loading/);
	await t.close();
});

test("when the model cannot run in this browser, one dim line says so and the scripted reply answers, then and after", async () => {
	let tries = 0;
	const broken: DemoModel = {
		async load() {
			tries++;
			throw new Error("no WebGPU, and WebAssembly failed");
		},
		async generate() {},
	};
	const t = new DemoTerm(80, null, () => {}, broken);
	await drain(t);
	await t.write(new TextEncoder().encode("what are you doing?\r"));
	const first = await drain(t);
	assert.match(first, /\x1b\[2m[^\x1b]*could not run[^\x1b]*\x1b\[0m/, "one dim line says why");
	assert.match(plain(first), /make migrate ENV=staging/, "the question's scripted run answers");
	assert.match(plain(first), /❯ [^]*\? for shortcuts/);
	await t.write(new TextEncoder().encode("and now?\r"));
	const second = plain(await drain(t));
	assert.match(second, /demo, so my replies here are scripted/);
	assert.doesNotMatch(second, /could not run/, "said once");
	assert.equal(tries, 1, "a model that failed is not loaded again");
	await t.close();
});

// The model downloads only when a visitor sends a message at the input bar: never as the page opens, as the mouse
// scrolls or moves over the terminal, or as the landing page's phone tour types into it. These go through the demo's
// own wiring (startDemo, attach, the page's model), with a stand-in shared worker that counts the workers started:
// the model's download starts in one, so none started means none downloaded.
const started: string[] = [];
class CountingWorker {
	port = { postMessage() {}, onmessage: null, start() {} };
	onerror = null;
	constructor(url: URL) {
		started.push(String(url));
	}
}
(globalThis as { SharedWorker?: unknown }).SharedWorker = CountingWorker;
(globalThis as { __DINE_LLM_WORKER__?: string }).__DINE_LLM_WORKER__ = "./demo-llm.js";

async function demoAgent() {
	(globalThis as { location?: unknown }).location = { search: "?usage=still" };
	const { startDemo } = await import("./demo.ts");
	const demo = startDemo("agents") as unknown as { states: Map<string, MachineState>; attach: (m: MachineState["machine"], agent: string, cols: number) => Promise<DemoTerm> };
	const ws = demo.states.get("m-workstation")!;
	const t = await demo.attach(ws.machine, "a1b2c3d4:0", 80);
	await drain(t);
	return t;
}

test("opening the demo, and its agent's terminal, downloads no model", async () => {
	// Counted from the start of this file: every terminal the tests above opened, and the yes they typed, count too.
	const t = await demoAgent();
	assert.deepEqual(started, []);
	await t.close();
});

test("scrolling and moving the mouse over the demo terminal downloads no model", async () => {
	started.length = 0;
	const t = await demoAgent();
	// What xterm sends for the wheel up and down, a hover's motion, and a click, while the agent's TUI has the mouse.
	for (const report of ["\x1b[<64;10;5M", "\x1b[<65;10;5M", "\x1b[<35;12;6M", "\x1b[<0;12;6M", "\x1b[<0;12;6m"]) await t.write(new TextEncoder().encode(report));
	// Typing alone, before Enter, sends nothing either.
	await t.write(new TextEncoder().encode("half a question"));
	await drain(t);
	assert.deepEqual(started, []);
	await t.close();
});

test("every message the landing page's phone tour types into the demo terminal gets the scripted reply and downloads no model", async () => {
	// The tour plays in the app itself (demo-tour.ts), which the landing page's phones show.
	const tour = readFileSync(new URL("./demo-tour.ts", import.meta.url), "utf8");
	const typed = [...tour.matchAll(/\bkeys\("((?:[^"\\]|\\.)*)"/g)].map((m) => JSON.parse(`"${m[1]}"`) as string).filter((s) => s !== "\r");
	assert.ok(typed.length > 0, "the tour types into the terminal");
	for (const said of typed) {
		started.length = 0;
		const t = await demoAgent();
		// One key at a time, as the tour sends them, then Enter.
		for (const ch of said) await t.write(new TextEncoder().encode(ch));
		await t.write(new TextEncoder().encode("\r"));
		assert.match(plain(await drain(t)), /make migrate ENV=staging/, `"${said}" answers the question`);
		assert.deepEqual(started, [], `"${said}" downloads no model`);
		await t.close();
	}
});

test("a question a visitor sends at the demo's input bar is what starts the model's download", async () => {
	started.length = 0;
	const t = await demoAgent();
	await t.write(new TextEncoder().encode("why integer cents?\r"));
	await new Promise((r) => setTimeout(r, 50));
	assert.equal(started.length, 1);
	assert.match(started[0], /demo-llm\.js$/);
	await t.close();
});

test("the download's progress fits on one line of the terminal, in as many of dine's words as fit", async () => {
	for (const [cols, words] of [[80, /^Loading a small model in your browser, 120 MB of 300 MB$/], [49, /^Loading a small model, 120 MB of 300 MB$/], [34, /^Loading the model, 120\/300 MB$/]] as const) {
		const t = new DemoTerm(cols, null, () => {}, fakeModel("Hi.").model);
		await drain(t);
		await t.write(new TextEncoder().encode("hi\r"));
		const line = plain(await drain(t)).match(/\x1b\[2K(Loading[^\r\n\x1b]*)/)?.[1] ?? "";
		assert.match(line, words, `${cols} columns`);
		assert.ok([...line].length < cols, `${cols} columns: ${line}`);
		await t.close();
	}
});

/** The lines `out` prints, without their escapes. */
const printed = (out: string) => out.replace(/\x1b\][^\x07]*\x07/g, "").replace(/\x1b\[[0-9;?]*[A-Za-z]/g, "").replace(/\r(?!\n)/g, "").split("\r\n");

/** The rows a terminal `cols` wide shows those lines in: a line longer than the terminal goes on in the next row, cut
 * wherever the row ends, as xterm does. */
const onScreen = (lines: string[], cols: number) =>
	lines.flatMap((l) => {
		const chars = [...l];
		const cut: string[] = [];
		for (let i = 0; i < chars.length; i += cols) cut.push(chars.slice(i, i + cols).join(""));
		return cut.length ? cut : [""];
	});

/** The lines the demo agent prints, from its first one to the input bar's rule, then after a yes, then after a message. */
async function conversation(cols: number): Promise<string[]> {
	const t = new DemoTerm(cols);
	const said = [await drain(t)];
	for (const typed of ["yes\r", "and now?\r"]) {
		await t.write(new TextEncoder().encode(typed));
		said.push(await drain(t));
	}
	await t.close();
	return said.flatMap((s) => printed(s.split(/─{3}/)[0]));
}

test("the demo agent's words wrap at spaces to the terminal's width, as Claude Code's do, on a phone and a wide screen", async () => {
	const words = (lines: string[]) => lines.join("\n").split(/\s+/).filter(Boolean);
	const whole = words(await conversation(1000));
	for (const cols of [54, 100]) {
		const lines = await conversation(cols);
		for (const l of lines) assert.ok([...l].length <= cols, `${cols} columns, wider: ${l}`);
		assert.deepEqual(words(onScreen(lines, cols)), whole, `${cols} columns: every word whole, none cut across rows`);
		// A reply's further line sits two columns in, under the text after the bullet, and starts only where its first
		// word would not fit on the line above.
		let reply = false;
		lines.forEach((l, i) => {
			const further = reply && /^  [^ ⎿]/.test(l);
			if (further) {
				const first = l.trim().split(" ")[0];
				assert.ok([...lines[i - 1]].length + 1 + [...first].length > cols, `${cols} columns, "${first}" fits after: ${lines[i - 1]}`);
			}
			reply = l.startsWith("● ") || further;
		});
	}
});

test("a demo terminal made narrower, as a phone turned upright, wraps what the agent says next to its new width", async () => {
	const t = new DemoTerm(100);
	await t.resize(54, 30);
	const lines = printed((await drain(t)).split(/─{3}/)[0]);
	for (const l of lines) assert.ok([...l].length <= 54, `wider than 54: ${l}`);
	await t.close();
});
