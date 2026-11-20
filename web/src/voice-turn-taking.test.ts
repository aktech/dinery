// Turn-taking in voice mode: what the engines hear arrives in pieces (a
// final result at each short pause), and a turn is sent only once the owner
// is done talking, as one message.
import { afterEach, test } from "node:test";
import assert from "node:assert/strict";
import type { EngineEvent, VoiceEngine } from "./voice-engine.ts";
import { VoiceSession, barHeading, type VoiceState } from "./voice-session.ts";

class FakeEngine implements VoiceEngine {
	readonly name = "Fake";
	said: string[] = [];
	hushes = 0;
	queued: number[] = [];
	private on: (e: EngineEvent) => void = () => {};
	private next = 1;
	start(on: (e: EngineEvent) => void) {
		this.on = on;
		return Promise.resolve();
	}
	speak(text: string) {
		this.said.push(text);
		const id = this.next++;
		this.queued.push(id);
		return id;
	}
	hush() {
		this.hushes++;
		this.queued = [];
	}
	speaking() {
		return this.queued.length > 0;
	}
	close() {}
	emit(e: EngineEvent) {
		this.on(e);
	}
	finish() {
		for (const id of this.queued.splice(0)) this.on({ kind: "spoken", id });
	}
}

const open: VoiceSession[] = [];
afterEach(() => {
	for (const s of open.splice(0)) s.close();
});

const settle = () => new Promise((r) => setTimeout(r, 0));

async function setup(levels?: { mic: number; out: number }, mode: "auto" | "push" = "auto") {
	const engine = new FakeEngine();
	const clock = { t: 1_000_000 };
	const sent: string[] = [];
	const states: VoiceState[] = [];
	const session = new VoiceSession({
		engine,
		send: async (text) => void sent.push(text),
		press() {},
		answer: async () => null,
		now: () => clock.t,
		onState: (s) => states.push(s),
		levels: levels && (() => levels),
		turns: () => ({ mode, pauseMs: 1200 }),
	});
	open.push(session);
	await session.start();
	session.setHandsFree(true);
	/** `ms` pass; the session checks whether the turn has ended. */
	const wait = async (ms: number) => {
		clock.t += ms;
		session.tick();
		await settle();
	};
	return { engine, clock, sent, session, wait, state: () => states[states.length - 1] };
}

/** What Chrome's on-device recognizer gives for one spoken phrase: words
 * as they come, then a final result at the pause after it. */
function phrase(engine: FakeEngine, text: string) {
	const w = text.split(" ");
	engine.emit({ kind: "start" });
	for (let i = 1; i < w.length; i++) engine.emit({ kind: "partial", text: w.slice(0, i).join(" ") });
	engine.emit({ kind: "turn", text });
}

test("a sentence said with natural pauses is sent once, as one message, after the owner is done", async () => {
	const t = await setup();
	// The owner's report: each pause sent half a sentence and the agent answered each.
	phrase(t.engine, "can you look at the login page");
	await t.wait(800);
	phrase(t.engine, "the button is misaligned on mobile");
	await t.wait(900);
	phrase(t.engine, "fix it and run the tests");
	await t.wait(700);
	assert.deepEqual(t.sent, [], "nothing is sent while the owner pauses briefly");
	assert.equal(t.state().draft, "can you look at the login page the button is misaligned on mobile fix it and run the tests");
	await t.wait(600);
	assert.deepEqual(t.sent, ["can you look at the login page the button is misaligned on mobile fix it and run the tests"]);
	await t.wait(5000);
	assert.equal(t.sent.length, 1, "never sent twice");
	assert.equal(t.state().draft, "");
});

test("words the recognizer never makes final (it restarted mid-phrase) are still sent, once, after a longer wait", async () => {
	const t = await setup();
	t.engine.emit({ kind: "start" });
	t.engine.emit({ kind: "partial", text: "deploy the staging build" });
	await t.wait(1500);
	assert.deepEqual(t.sent, [], "words not final yet may still change");
	await t.wait(3000);
	assert.deepEqual(t.sent, ["deploy the staging build"]);
	await t.wait(5000);
	assert.equal(t.sent.length, 1);
});

test("a turn that clearly goes on (a trailing 'and', 'so', 'but' or comma) waits longer before it is sent", async () => {
	for (const unfinished of ["rename the module and", "the build fails so", "it works, but", "first check the logs,"]) {
		const t = await setup();
		phrase(t.engine, unfinished);
		await t.wait(1300);
		assert.deepEqual(t.sent, [], unfinished);
		phrase(t.engine, "then push it");
		await t.wait(1300);
		assert.deepEqual(t.sent, [`${unfinished} then push it`]);
	}
});

test("an unfinished turn is still sent when the owner says nothing more", async () => {
	const t = await setup();
	phrase(t.engine, "update the readme and");
	await t.wait(2900);
	assert.deepEqual(t.sent, ["update the readme and"]);
});

/** dine is reading the agent's reply to the owner's first message. */
async function replying(t: Awaited<ReturnType<typeof setup>>) {
	phrase(t.engine, "what does the build script do");
	await t.wait(1300);
	t.session.agent({ status: { state: "working" }, screen: "> what does the build script do\n\n⏺ It builds a release and copies it to the server. Then" });
	assert.ok(t.engine.speaking());
}

test("talking over dine only stops its speech; the owner's whole turn is sent once, after they are done", async () => {
	const t = await setup({ mic: 0.4, out: 0.3 });
	await replying(t);
	phrase(t.engine, "wait stop");
	assert.equal(t.engine.hushes, 1, "barge-in stops the speech at once");
	assert.deepEqual(t.sent, ["what does the build script do"], "but sends nothing yet");
	await t.wait(700);
	phrase(t.engine, "use the release profile instead");
	await t.wait(1300);
	assert.deepEqual(t.sent, ["what does the build script do", "wait stop use the release profile instead"]);
});

test("dine's speech heard back is never part of the owner's turn", async () => {
	const t = await setup({ mic: 0.03, out: 0.3 });
	await replying(t);
	phrase(t.engine, "it builds a release and copies it to the server");
	await t.wait(1300);
	assert.equal(t.engine.hushes, 0);
	assert.deepEqual(t.sent, ["what does the build script do"]);
	assert.equal(t.state().draft, "");
});

test("a turn that ends while dine has started speaking waits until the speech is over", async () => {
	const t = await setup();
	await replying(t);
	t.engine.finish();
	await t.wait(2000);
	phrase(t.engine, "and the tests too");
	t.session.agent({ status: { state: "working" }, screen: "> what does the build script do\n\n⏺ It builds a release and copies it to the server. Then it signs it. Done" });
	assert.ok(t.engine.speaking());
	await t.wait(2000);
	assert.equal(t.sent.length, 1, "not while dine speaks");
	t.engine.finish();
	await settle();
	assert.deepEqual(t.sent, ["what does the build script do", "and the tests too"]);
});

test("push-to-talk: only words said while the button is held count, however long the pauses, and they are sent once on release", async () => {
	const t = await setup(undefined, "push");
	phrase(t.engine, "background chatter");
	await t.wait(5000);
	assert.deepEqual(t.sent, []);
	t.session.press();
	assert.equal(t.state().holding, true);
	phrase(t.engine, "look at the failing test");
	await t.wait(4000);
	phrase(t.engine, "in the parser");
	await t.wait(4000);
	assert.deepEqual(t.sent, [], "never sent while held");
	assert.equal(t.state().draft, "look at the failing test in the parser");
	t.session.release();
	await settle();
	assert.equal(t.state().holding, false);
	assert.deepEqual(t.sent, ["look at the failing test in the parser"]);
	phrase(t.engine, "more chatter");
	await t.wait(5000);
	assert.equal(t.sent.length, 1);
});

test("push-to-talk: words still being recognized at release are waited for, then sent at once", async () => {
	const t = await setup(undefined, "push");
	t.session.press();
	t.engine.emit({ kind: "start" });
	t.engine.emit({ kind: "partial", text: "run the" });
	t.session.release();
	await t.wait(500);
	assert.deepEqual(t.sent, []);
	t.engine.emit({ kind: "turn", text: "run the linter" });
	await settle();
	assert.deepEqual(t.sent, ["run the linter"]);
});

test("push-to-talk: a short word whose words come only after release is still sent", async () => {
	const t = await setup(undefined, "push");
	t.session.press();
	// dined's own detector says the owner started, and gives the words once they stop.
	t.engine.emit({ kind: "start" });
	t.session.release();
	await t.wait(900);
	t.engine.emit({ kind: "turn", text: "yes" });
	await settle();
	assert.deepEqual(t.sent, ["yes"]);
});

test("push-to-talk: pressing while dine speaks stops it, and nothing is sent until release", async () => {
	const t = await setup(undefined, "push");
	t.session.press();
	phrase(t.engine, "what does the build script do");
	t.session.release();
	await settle();
	t.session.agent({ status: { state: "working" }, screen: "> what does the build script do\n\n⏺ It builds a release and copies it to the server. Then" });
	assert.ok(t.engine.speaking());
	t.session.press();
	assert.equal(t.engine.hushes, 1);
	phrase(t.engine, "skip that");
	await t.wait(3000);
	assert.equal(t.sent.length, 1);
	t.session.release();
	await settle();
	assert.deepEqual(t.sent, ["what does the build script do", "skip that"]);
});

test("the bar's heading says what happens next: listening, the seconds until the words are sent, or talking while held", () => {
	const s: VoiceState = { phase: "listening", draft: "", heard: "", handsFree: true, error: null, engine: "Fake", sendAt: null, holding: false };
	assert.equal(barHeading(s, "auto", 0), "Listening");
	assert.equal(barHeading({ ...s, phase: "hearing", draft: "fix the" }, "auto", 0), "Hearing you");
	assert.equal(barHeading({ ...s, phase: "hearing", draft: "fix it", sendAt: 2400 }, "auto", 1000), "Sending in 2s");
	assert.equal(barHeading({ ...s, phase: "hearing", draft: "fix it", sendAt: 1300 }, "auto", 1000), "Sending in 1s");
	assert.equal(barHeading(s, "push", 0), "Hold to talk");
	assert.equal(barHeading({ ...s, phase: "hearing", holding: true }, "push", 0), "Talking: let go to send");
	assert.equal(barHeading({ ...s, phase: "speaking" }, "auto", 0), "Speaking");
	assert.equal(barHeading({ ...s, phase: "speaking", draft: "and", sendAt: 500 }, "auto", 0), "Speaking", "a turn waits for dine's speech");
});

test("Send now sends the words heard so far at once, as one message, and stops dine's speech if it is talking", async () => {
	const t = await setup();
	phrase(t.engine, "summarize the diff");
	t.session.sendDraft();
	await settle();
	assert.deepEqual(t.sent, ["summarize the diff"]);
	await t.wait(3000);
	assert.equal(t.sent.length, 1, "the turn is not sent again when the pause ends");
	t.session.agent({ status: { state: "working" }, screen: "> summarize the diff\n\n⏺ It renames two files. Then" });
	assert.ok(t.engine.speaking());
	t.session.editDraft("and list them");
	t.session.sendDraft();
	await settle();
	assert.equal(t.engine.hushes, 1);
	assert.deepEqual(t.sent, ["summarize the diff", "and list them"]);
});

test("the countdown shows only once the words are final, so it never jumps", async () => {
	const t = await setup();
	t.engine.emit({ kind: "start" });
	t.engine.emit({ kind: "partial", text: "rename the" });
	assert.equal(t.state().sendAt, null);
	t.engine.emit({ kind: "turn", text: "rename the file" });
	assert.equal(t.state().sendAt, t.clock.t + 1200);
});
