import { afterEach, test } from "node:test";
import assert from "node:assert/strict";
import type { EngineEvent, VoiceEngine } from "./voice-engine.ts";
import { VoiceSession, type VoiceState } from "./voice-session.ts";
import { NEVER_SPOKEN, SPIN_SCREENS } from "./voice-screens.fixture.ts";

/** Turns end the moment their words are final: when turns end is tested in voice-turn-taking.test.ts. */
const INSTANT = () => ({ mode: "auto" as const, pauseMs: 0 });

/** An engine that records what it is asked to say and lets a test play
 * what the owner says. */
class FakeEngine implements VoiceEngine {
	readonly name = "Fake";
	said: string[] = [];
	hushes = 0;
	queued: number[] = [];
	private on: (e: EngineEvent) => void = () => {};
	private next = 1;

	start(on: (e: EngineEvent) => void): Promise<void> {
		this.on = on;
		return Promise.resolve();
	}
	speak(text: string): number {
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
	/** Plays an event as if it came from the microphone or the speaker. */
	emit(e: EngineEvent) {
		this.on(e);
	}
	/** Everything queued finishes playing. */
	finish() {
		for (const id of this.queued.splice(0)) this.on({ kind: "spoken", id });
	}
}

// A session left open by a failed test would keep its timer running.
const open: VoiceSession[] = [];
afterEach(() => {
	for (const s of open.splice(0)) s.close();
});

function setup(opts: { answer?: string | null; levels?: { mic: number; out: number } } = {}) {
	const engine = new FakeEngine();
	const clock = { t: 1_000_000 };
	const sent: string[] = [];
	const pressed: string[] = [];
	const asked: number[] = [];
	const states: VoiceState[] = [];
	const session = new VoiceSession({
		turns: INSTANT,
		engine,
		send: async (text) => {
			sent.push(text);
		},
		press: (keys) => pressed.push(keys),
		answer: async (since) => {
			asked.push(since);
			return opts.answer ?? null;
		},
		now: () => clock.t,
		onState: (s) => states.push(s),
		levels: opts.levels && (() => opts.levels!),
	});
	open.push(session);
	const state = () => states[states.length - 1];
	return { engine, clock, sent, pressed, asked, session, state };
}

/** Lets pending promises (send, answer) settle. */
const settle = () => new Promise((r) => setTimeout(r, 0));

const ASK = "what does the build script do";

/** A Claude Code screen after the owner asked ASK and the agent wrote `reply`. */
const screen = (reply: string, extra = "") => `╭──────────╮\n│ ✻ Welcome │\n╰──────────╯\n\n> ${ASK}\n\n${extra}${reply}\n\n╭──────────╮\n│ >        │\n╰──────────╯\n  ? for shortcuts`;

/** A session whose owner has just asked ASK hands-free. */
async function asked(opts: { answer?: string | null; levels?: { mic: number; out: number } } = {}) {
	const t = setup(opts);
	await t.session.start();
	t.session.setHandsFree(true);
	t.engine.emit({ kind: "turn", text: ASK });
	await settle();
	return t;
}

test("hands-free: what the owner says is sent as the agent's next message at once", async () => {
	const { engine, sent, session, state } = setup();
	await session.start();
	session.setHandsFree(true);
	engine.emit({ kind: "partial", text: "run the" });
	assert.equal(state().phase, "hearing");
	assert.equal(state().draft, "run the");
	engine.emit({ kind: "turn", text: "run the tests" });
	await settle();
	assert.deepEqual(sent, ["run the tests"]);
	assert.equal(state().draft, "");
	assert.equal(state().heard, "run the tests");
	session.close();
});

test("hands-free off: a turn waits as a draft until the owner sends it; empty turns are ignored", async () => {
	const { engine, sent, session, state } = setup();
	await session.start();
	engine.emit({ kind: "turn", text: "   " });
	engine.emit({ kind: "turn", text: "fix the parser" });
	await settle();
	assert.deepEqual(sent, []);
	assert.equal(state().draft, "fix the parser");
	engine.emit({ kind: "turn", text: "and add a test" });
	assert.equal(state().draft, "fix the parser and add a test");
	session.sendDraft();
	await settle();
	assert.deepEqual(sent, ["fix the parser and add a test"]);
	assert.equal(state().draft, "");
	session.close();
});

test("hands-free: once the owner edits the draft, their next turn joins it for review", async () => {
	const { engine, sent, session, state } = setup();
	await session.start();
	session.setHandsFree(true);
	session.editDraft("rename parse_args");
	engine.emit({ kind: "partial", text: "in the" });
	assert.equal(state().draft, "rename parse_args in the");
	engine.emit({ kind: "turn", text: "in the CLI" });
	await settle();
	assert.deepEqual(sent, []);
	assert.equal(state().draft, "rename parse_args in the CLI");
	session.sendDraft();
	engine.emit({ kind: "turn", text: "thanks" });
	await settle();
	assert.deepEqual(sent, ["rename parse_args in the CLI", "thanks"]);
	session.close();
});

test("while the agent works, each of its sentences is spoken the moment it is complete on screen", async () => {
	const { engine, clock, session, state } = await asked();
	clock.t += 300;
	session.agent({ status: { state: "working" }, screen: screen("⏺ It builds a rel") });
	assert.deepEqual(engine.said, []);
	clock.t += 200;
	session.agent({ status: { state: "working" }, screen: screen("⏺ It builds a release into dist/. Then it wri") });
	assert.deepEqual(engine.said, ["It builds a release into dist/."]);
	assert.equal(state().phase, "speaking");
	clock.t += 200;
	session.agent({ status: { state: "working" }, screen: screen("⏺ It builds a release into dist/. Then it writes an install script. Done") });
	assert.deepEqual(engine.said, ["It builds a release into dist/.", "Then it writes an install script."]);
	assert.deepEqual(session.metrics().textToSpeakMs, [0, 0]);
	session.close();
});

test("when the agent is done, its own record of the reply finishes the turn without repeating anything", async () => {
	const { engine, clock, asked: since, session, state } = await asked({ answer: "It builds a release into dist/. It also signs it." });
	const sentAt = clock.t;
	session.agent({ status: { state: "working" }, screen: screen("⏺ It builds a release into dist/. It al") });
	clock.t += 1000;
	session.agent({ status: { state: "idle" }, since: clock.t, screen: screen("⏺ It builds a release into dist/. It also signs") });
	await settle();
	assert.deepEqual(since, [sentAt - 5000]);
	assert.deepEqual(engine.said, ["It builds a release into dist/.", "It also signs it."]);
	engine.finish();
	assert.equal(state().phase, "listening");
	session.close();
});

test("with no record from the harness, the screen's reply finishes the turn", async () => {
	const { engine, session } = await asked();
	session.agent({ status: { state: "working" }, screen: screen("⏺ It builds a release. It also") });
	session.agent({ status: { state: "idle" }, screen: screen("⏺ It builds a release. It also signs it") });
	await settle();
	assert.deepEqual(engine.said, ["It builds a release.", "It also signs it."]);
	session.close();
});

test("a quick turn already finished by the first snapshot is still read out", async () => {
	const { engine, clock, session } = await asked();
	session.agent({ status: { state: "idle" }, since: clock.t + 50, screen: screen("⏺ Done.") });
	await settle();
	assert.deepEqual(engine.said, ["Done."]);
	session.close();
});

const MENU = "⏺ Bash(rm -rf dist)\n\n│ Do you want to proceed?                │\n│ ❯ 1. Yes                               │\n│   2. Yes, and don't ask again for rm   │\n│   3. No, and tell Claude what to do    │";

test("an agent waiting on a menu is heard as its question, and saying a choice presses its key", async () => {
	const t = await asked({ answer: "Removed dist." });
	const { engine, sent, pressed, session } = t;
	session.agent({ status: { state: "working" }, screen: screen("⏺ I will clean first.") });
	session.agent({ status: { state: "needs_input" }, screen: screen(`⏺ I will clean first.\n\n${MENU}`) });
	assert.deepEqual(engine.said, ["I will clean first.", "Do you want to proceed? Say one: Yes. Two: Yes, and don't ask again for rm. Three: No, and tell Claude what to do."]);
	session.agent({ status: { state: "needs_input" }, screen: screen(`⏺ I will clean first.\n\n${MENU}`) });
	assert.equal(engine.said.length, 2, "the question is said once");
	engine.finish();
	t.clock.t += 2000;
	engine.emit({ kind: "turn", text: "Option one." });
	await settle();
	assert.deepEqual(pressed, ["1"]);
	assert.deepEqual(sent, [ASK], "a choice is pressed, not sent");
	session.agent({ status: { state: "working" }, screen: screen("⏺ I will clean first.") });
	session.agent({ status: { state: "idle" }, screen: screen("⏺ I will clean first. Removed dist.") });
	await settle();
	assert.deepEqual(engine.said.slice(2), ["Removed dist."]);
	session.close();
});

test("words that pick no choice are sent as a message, and a wait with no menu reads the last line", async () => {
	const t = await asked();
	const { engine, sent, pressed, session } = t;
	session.agent({ status: { state: "needs_input" }, screen: "$ deploy\nEnter the release name:\n" });
	assert.deepEqual(engine.said, ["Enter the release name:"]);
	engine.finish();
	t.clock.t += 2000;
	engine.emit({ kind: "turn", text: "spring cleanup" });
	await settle();
	assert.deepEqual(pressed, []);
	assert.deepEqual(sent, [ASK, "spring cleanup"]);
	session.close();
});

test("progress is off by default: a quiet agent at work is never narrated", async () => {
	const { engine, clock, session } = await asked();
	session.agent({ status: { state: "working" }, activity: "✻ Compiling… (12s · esc to interrupt)", screen: screen("", "⏺ Bash(cargo test --locked)\n") });
	for (let i = 0; i < 20; i++) {
		clock.t += 5000;
		session.tick();
	}
	assert.deepEqual(engine.said, []);
	session.close();
});

test("with progress on, dine says in its own words what the agent does, at most once every 20 s, never a spinner's word", async () => {
	const t = setup();
	let on = true;
	const session = new VoiceSession({
		turns: INSTANT, engine: t.engine, send: async () => {}, press() {}, answer: async () => null, now: () => t.clock.t, onState() {}, speakProgress: () => on });
	open.push(session);
	await session.start();
	session.setHandsFree(true);
	t.engine.emit({ kind: "turn", text: ASK });
	await settle();
	const work = (extra: string) => session.agent({ status: { state: "working" }, activity: "✻ Reticulating… (3s · esc to interrupt)", screen: screen("", extra) });
	work("⏺ Read(scripts/package.sh)\n  ⎿  Read 80 lines\n");
	t.clock.t += 4000;
	session.tick();
	assert.deepEqual(t.engine.said, ["Still working, reading package.sh."]);
	t.engine.finish();
	work("⏺ Read(scripts/package.sh)\n⏺ Bash(cargo test --locked)\n");
	t.clock.t += 10_000;
	session.tick();
	assert.equal(t.engine.said.length, 1, "not within 20 s");
	t.clock.t += 10_000;
	session.tick();
	assert.deepEqual(t.engine.said.slice(1), ["Still working, running cargo test."]);
	t.engine.finish();
	on = false;
	work("⏺ Grep(pattern)\n");
	t.clock.t += 60_000;
	session.tick();
	assert.equal(t.engine.said.length, 2, "turned off");
	assert.ok(t.engine.said.every((x) => !/reticulating/i.test(x)));
});

test("metrics: the time from the owner's last word to the message being queued", async () => {
	const { engine, clock, session } = setup();
	await session.start();
	engine.emit({ kind: "turn", text: "fix it" });
	clock.t += 2000;
	session.sendDraft();
	await settle();
	assert.deepEqual(session.metrics().heardToSentMs, [2000]);
	session.close();
});

test("dine never types into the agent on its own, whatever the agent shows", async () => {
	const { clock, sent, pressed, session } = setup();
	await session.start();
	session.setHandsFree(true);
	session.agent({ status: { state: "needs_input" }, screen: MENU });
	session.agent({ status: { state: "working" }, screen: "⏺ Bash(ls)" });
	clock.t += 10_000;
	session.tick();
	session.agent({ status: { state: "idle" }, since: clock.t, screen: "Done." });
	await settle();
	assert.deepEqual(sent, []);
	assert.deepEqual(pressed, []);
	session.close();
});

test("a message that cannot be sent is kept as the draft and the bar says why", async () => {
	const engine = new FakeEngine();
	let last: VoiceState | null = null;
	const session = new VoiceSession({
		turns: INSTANT,
		engine,
		send: () => Promise.reject(new Error("The agent is not running.")),
		press: () => {},
		answer: async () => null,
		now: () => 0,
		onState: (s) => (last = s),
	});
	open.push(session);
	await session.start();
	session.setHandsFree(true);
	engine.emit({ kind: "turn", text: "run the tests" });
	await settle();
	assert.equal(last!.phase, "error");
	assert.equal(last!.error, "The agent is not running.");
	assert.equal(last!.draft, "run the tests");
	engine.emit({ kind: "error", message: "The microphone was unplugged." });
	assert.equal(last!.error, "The microphone was unplugged.");
	session.close();
});

test("a microphone that cannot open is an error on the bar, in the engine's words", async () => {
	const { engine, session, state } = setup();
	engine.start = () => Promise.reject(new Error("Microphone access was denied."));
	await session.start();
	assert.equal(state().phase, "error");
	assert.equal(state().error, "Microphone access was denied.");
	assert.equal(state().engine, "Fake");
});

test("the owner starting to talk stops dine's speech at once", async () => {
	const { engine, session, state } = await asked();
	session.agent({ status: { state: "working" }, screen: screen("⏺ It builds a release. Then") });
	assert.equal(engine.hushes, 0);
	engine.emit({ kind: "start" });
	assert.equal(engine.hushes, 1);
	assert.equal(state().phase, "hearing");
	engine.emit({ kind: "start" });
	assert.equal(engine.hushes, 1, "nothing to stop the second time");
	session.close();
});

test("when speech finishes, the bar goes back to showing the agent at work", async () => {
	const { engine, session, state } = await asked();
	session.agent({ status: { state: "working" }, screen: screen("⏺ It builds a release. Then") });
	assert.equal(state().phase, "speaking");
	engine.finish();
	assert.equal(state().phase, "working");
	session.close();
});

// The feedback loop: dine's speech reaches the microphone and comes back as words.
const REPLY = "It builds a release and copies it to the server.";
const ECHO = { mic: 0.03, out: 0.3 };

/** A session that has spoken REPLY after the owner's ASK, with levels as given. */
async function speaking(levels = ECHO) {
	const t = await asked({ levels });
	t.session.agent({ status: { state: "working" }, screen: screen(`⏺ ${REPLY} Then`) });
	assert.ok(t.engine.said.some((x) => x.includes("copies it to the server")), JSON.stringify(t.engine.said));
	assert.ok(t.engine.speaking());
	return t;
}

/** The engine hears dine's own speech, as a microphone next to the speaker does. */
function echo(engine: FakeEngine, text: string) {
	engine.emit({ kind: "start" });
	engine.emit({ kind: "partial", text });
	engine.emit({ kind: "turn", text });
}

test("dine's own speech heard back while it plays is never sent, and does not stop it", async () => {
	const t = await speaking();
	for (const said of [...t.engine.said]) echo(t.engine, said.toLowerCase().replace(/[.,]/g, ""));
	await settle();
	assert.deepEqual(t.sent, [ASK]);
	assert.equal(t.engine.hushes, 0, "an echo at the playback's level is no barge-in");
	assert.equal(t.state().draft, "");
});

test("an echo whose words end just after the speech stopped is not sent", async () => {
	const t = await speaking();
	t.engine.finish();
	t.clock.t += 700;
	t.engine.emit({ kind: "turn", text: "it builds a release and copies it to the server" });
	await settle();
	assert.deepEqual(t.sent, [ASK]);
});

test("words matching what dine said in the last 30 s are dropped; new words are sent", async () => {
	const t = await speaking();
	t.engine.finish();
	t.clock.t += 10_000;
	t.engine.emit({ kind: "turn", text: "copies it to the server" });
	await settle();
	assert.deepEqual(t.sent, [ASK]);
	t.engine.emit({ kind: "turn", text: "now deploy it to staging" });
	await settle();
	assert.deepEqual(t.sent, [ASK, "now deploy it to staging"]);
});

test("the owner talking louder than the playback stops it, and their words are sent once it has stopped", async () => {
	const t = await speaking({ mic: 0.4, out: 0.3 });
	t.engine.emit({ kind: "start" });
	assert.equal(t.engine.hushes, 1);
	assert.equal(t.engine.speaking(), false);
	t.engine.emit({ kind: "turn", text: "stop and run the linter" });
	await settle();
	assert.deepEqual(t.sent, [ASK, "stop and run the linter"]);
});

test("one utterance is one message: the same words heard again while they are being sent are not sent again", async () => {
	const t = setup();
	let release = () => {};
	const sent: string[] = [];
	const engine = t.engine;
	const session = new VoiceSession({
		turns: INSTANT,
		engine,
		send: (text) => {
			sent.push(text);
			return new Promise<void>((r) => (release = r));
		},
		press() {},
		answer: async () => null,
		now: () => t.clock.t,
		onState() {},
	});
	open.push(session);
	await session.start();
	session.setHandsFree(true);
	engine.emit({ kind: "turn", text: "run the tests" });
	engine.emit({ kind: "turn", text: "run the tests" });
	release();
	await settle();
	assert.deepEqual(sent, ["run the tests"]);
});

for (const [harness, raw] of Object.entries(SPIN_SCREENS)) {
	test(`${harness}: nothing of a working, waiting or finished screen with spinners is spoken but the reply`, async () => {
		const t = setup();
		const session = new VoiceSession({
		turns: INSTANT, engine: t.engine, send: async () => {}, press() {}, answer: async () => null, now: () => t.clock.t, onState() {}, speakProgress: () => true });
		open.push(session);
		await session.start();
		session.setHandsFree(true);
		t.engine.emit({ kind: "turn", text: "fix the flaky test" });
		await settle();
		const spinner = raw.split("\n").find((l) => /esc to/.test(l)) ?? null;
		for (let i = 0; i < 6; i++) {
			session.agent({ status: { state: "working" }, activity: spinner, screen: raw });
			t.clock.t += 25_000;
			session.tick();
			t.engine.finish();
		}
		session.agent({ status: { state: "needs_input" }, screen: raw });
		t.engine.finish();
		session.agent({ status: { state: "working" }, screen: raw });
		session.agent({ status: { state: "idle" }, screen: raw });
		await settle();
		const said = t.engine.said.filter((x) => !/^Still working/.test(x));
		assert.deepEqual(said, ["I'll look at the test first."], JSON.stringify(t.engine.said));
		// dine's own progress words are the only other thing said.
		for (const x of t.engine.said) assert.doesNotMatch(x.replace(/^Still working(, running cargo test)?\.$/, ""), NEVER_SPOKEN, x);
	});
}
