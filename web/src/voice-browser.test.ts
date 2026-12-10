import { test } from "node:test";
import assert from "node:assert/strict";
import { browserDictation, browserEngine, browserVoiceGap, hearsOnDevice, recognizes } from "./voice-browser.ts";
import { Dictation, type DictationState } from "./voice-dictation.ts";

// Chrome 139+: recognition that can be told to stay on the device.
class LocalRec {
	static async available() {
		return "available";
	}
}
Object.assign(LocalRec.prototype, { processLocally: false });
// Safari: recognition with no way to keep it on the device.
class ServerRec {}
const voices = (...local: boolean[]) => ({
	speak() {},
	cancel() {},
	getVoices: () => local.map((l, i) => ({ name: `v${i}`, lang: "en-GB", localService: l, default: false })),
});

test("a browser that can recognize speech and speak on the device has no gap", () => {
	assert.equal(browserVoiceGap({ SpeechRecognition: LocalRec, speechSynthesis: voices(false, true) }), null);
	assert.equal(browserVoiceGap({ webkitSpeechRecognition: LocalRec, speechSynthesis: voices(true) }), null);
});

test("the gap says what this browser cannot do on the device and points to the speech servers", () => {
	const fix = "set up your speech servers in Settings > Connectors.";
	assert.equal(
		browserVoiceGap({ webkitSpeechRecognition: ServerRec, speechSynthesis: voices(true) }),
		`This browser cannot recognize speech on the device: ${fix}`,
	);
	assert.equal(browserVoiceGap({ speechSynthesis: voices(true) }), `This browser cannot recognize speech on the device: ${fix}`);
	assert.equal(
		browserVoiceGap({ SpeechRecognition: LocalRec, speechSynthesis: voices(false) }),
		`This browser cannot speak on the device: ${fix}`,
	);
	assert.equal(browserVoiceGap({ SpeechRecognition: LocalRec }), `This browser cannot speak on the device: ${fix}`);
	assert.equal(browserVoiceGap({}), `This browser cannot recognize speech or speak on the device: ${fix}`);
});

test("voices the browser has not listed yet are not a gap; start waits for them", () => {
	assert.equal(browserVoiceGap({ SpeechRecognition: LocalRec, speechSynthesis: voices() }), null);
});

type Voice = { name: string; lang: string; localService: boolean; default: boolean };
const CLOUD: Voice = { name: "Google UK English", lang: "en-GB", localService: false, default: true };
const LOCAL: Voice = { name: "Daniel", lang: "en-GB", localService: true, default: false };

// A fake browser: recognition, speech and timers the test drives by hand.
function fakeWindow(opts: { pack?: string; install?: boolean; voices?: Voice[]; cloud?: boolean } = {}) {
	const recs: FakeRec[] = [];
	const spoken: FakeUtterance[] = [];
	const asked: unknown[] = [];
	const installed: unknown[] = [];
	let cancels = 0;
	let list = opts.voices ?? [CLOUD, LOCAL];
	let voicesChanged: (() => void)[] = [];
	let timers: { fn: () => void; at: number }[] = [];
	let now = 0;
	class FakeRec {
		continuous = false;
		interimResults = false;
		lang = "";
		started = 0;
		stopped = 0;
		onstart: (() => void) | null = null;
		onend: (() => void) | null = null;
		onerror: ((e: { error: string }) => void) | null = null;
		onresult: ((e: unknown) => void) | null = null;
		onspeechstart: (() => void) | null = null;
		results: { isFinal: boolean; 0: { transcript: string } }[] = [];
		declare processLocally: boolean;
		static async available(o: unknown) {
			asked.push(o);
			return opts.pack ?? "available";
		}
		static async install(o: unknown) {
			installed.push(o);
			return opts.install ?? true;
		}
		constructor() {
			recs.push(this);
		}
		start() {
			this.started++;
			this.results = [];
		}
		stop() {
			this.stopped++;
		}
		abort() {
			this.stopped++;
		}
		/** Adds a result, or replaces the last one while it is interim, like Chrome. */
		hear(text: string, isFinal: boolean) {
			const last = this.results[this.results.length - 1];
			const i = last && !last.isFinal ? this.results.length - 1 : this.results.length;
			this.results[i] = { isFinal, 0: { transcript: text } };
			this.onresult?.({ resultIndex: i, results: this.results });
		}
	}
	// Safari, or Chrome's default: recognition with no way to keep it on the device.
	if (opts.cloud) Object.assign(FakeRec, { available: undefined, install: undefined });
	else Object.assign(FakeRec.prototype, { processLocally: false });
	class FakeUtterance {
		text: string;
		voice: Voice | null = null;
		onend: (() => void) | null = null;
		onerror: ((e: { error: string }) => void) | null = null;
		constructor(text: string) {
			this.text = text;
		}
	}
	const win = {
		SpeechRecognition: FakeRec,
		SpeechSynthesisUtterance: FakeUtterance,
		speechSynthesis: {
			speak(u: FakeUtterance) {
				spoken.push(u);
			},
			cancel() {
				cancels++;
			},
			getVoices: () => list,
			addEventListener(_: string, fn: () => void) {
				voicesChanged.push(fn);
			},
			removeEventListener(_: string, fn: () => void) {
				voicesChanged = voicesChanged.filter((f) => f !== fn);
			},
		},
		navigator: { language: "en-GB" },
		setTimeout(fn: () => void, ms: number) {
			const t = { fn, at: now + ms };
			timers.push(t);
			return t;
		},
		clearTimeout(t: unknown) {
			timers = timers.filter((x) => x !== t);
		},
	};
	return {
		win,
		recs,
		spoken,
		asked,
		installed,
		cancels: () => cancels,
		/** The browser finishes loading its voices. */
		loadVoices(v: Voice[]) {
			list = v;
			for (const fn of voicesChanged) fn();
		},
		/** Moves the clock on, running timers that come due. */
		wait(ms: number) {
			now += ms;
			const due = timers.filter((t) => t.at <= now);
			timers = timers.filter((t) => t.at > now);
			for (const t of due) t.fn();
		},
	};
}

const settle = () => new Promise((r) => setImmediate(r));

/** Starts an engine on a fake window; returns its events and the open recognizer. */
async function started(f = fakeWindow()) {
	const events: unknown[] = [];
	const engine = browserEngine(f.win);
	const opening = engine.start((e) => events.push(e));
	await settle();
	const rec = f.recs[f.recs.length - 1];
	rec.onstart?.();
	await opening;
	return { engine, events, rec, f };
}

test("start unlocks speech inside the tap, before anything waits, with a voice on the device", () => {
	const f = fakeWindow();
	browserEngine(f.win).start(() => {});
	assert.equal(f.spoken.length, 1);
	assert.equal(f.spoken[0].text, "");
	assert.equal(f.spoken[0].voice, LOCAL);
});

test("start listens on the device, continuously with interim words in the owner's language, then says ready", async () => {
	const { engine, events, rec, f } = await started();
	assert.equal(engine.name, "This browser (on device)");
	assert.deepEqual(f.asked, [{ langs: ["en-GB"], processLocally: true }]);
	assert.equal(rec.processLocally, true);
	assert.equal(rec.continuous, true);
	assert.equal(rec.interimResults, true);
	assert.equal(rec.lang, "en-GB");
	assert.equal(rec.started, 1);
	assert.deepEqual(events, [{ kind: "ready" }]);
});

test("a language pack that is not on the device yet is installed first", async () => {
	const { rec, f } = await started(fakeWindow({ pack: "downloadable" }));
	assert.deepEqual(f.installed, [{ langs: ["en-GB"], processLocally: true }]);
	assert.equal(rec.started, 1);
});

test("start refuses, in plain words, when the language cannot be recognized on the device", async () => {
	for (const f of [fakeWindow({ pack: "unavailable" }), fakeWindow({ pack: "downloadable", install: false })]) {
		await assert.rejects(browserEngine(f.win).start(() => {}), /cannot recognize en-GB on the device/);
		assert.equal(f.recs.length, 0);
	}
});

test("start refuses a browser with no way to recognize on the device", async () => {
	const f = fakeWindow();
	const win = { ...f.win, SpeechRecognition: undefined, webkitSpeechRecognition: ServerRec };
	await assert.rejects(browserEngine(win).start(() => {}), /cannot recognize speech on the device/);
});

test("start waits for the browser to list its voices, and refuses when none is on the device", async () => {
	const f = fakeWindow({ voices: [] });
	const events: unknown[] = [];
	const opening = browserEngine(f.win).start((e) => events.push(e));
	await settle();
	f.loadVoices([CLOUD, LOCAL]);
	await settle();
	f.recs[0].onstart?.();
	await opening;
	assert.deepEqual(events, [{ kind: "ready" }]);

	const g = fakeWindow({ voices: [] });
	const refusing = browserEngine(g.win).start(() => {});
	await settle();
	g.loadVoices([CLOUD]);
	g.wait(1000);
	await assert.rejects(refusing, /cannot speak on the device/);
	assert.equal(g.recs.length, 0);
});

test("a piece starts on the first words, grows as partials, and ends the moment its words are final", async () => {
	const { events, rec } = await started();
	events.length = 0;
	rec.hear("fix the", false);
	rec.hear("fix the parser", true);
	assert.deepEqual(events, [
		{ kind: "start" },
		{ kind: "partial", text: "fix the" },
		{ kind: "partial", text: "fix the parser" },
		{ kind: "turn", text: "fix the parser" },
	]);
	rec.hear("and run", false);
	rec.hear("and run the tests", true);
	assert.deepEqual(events.slice(4), [
		{ kind: "start" },
		{ kind: "partial", text: "and run" },
		{ kind: "partial", text: "and run the tests" },
		{ kind: "turn", text: "and run the tests" },
	]);
});

test("when the browser stops listening on its own, listening starts again", async () => {
	const { rec, events } = await started();
	rec.onerror?.({ error: "no-speech" });
	rec.onend?.();
	assert.equal(rec.started, 2);
	assert.deepEqual(events, [{ kind: "ready" }]);
});

test("a refused microphone is an error in plain words, and listening does not loop", async () => {
	const { rec, events } = await started();
	rec.onerror?.({ error: "not-allowed" });
	rec.onend?.();
	assert.equal(rec.started, 1);
	assert.equal(events.length, 2);
	assert.match((events[1] as { message: string }).message, /microphone/i);
});

test("an error before listening begins rejects start", async () => {
	const f = fakeWindow();
	const opening = browserEngine(f.win).start(() => {});
	await settle();
	f.recs[0].onerror?.({ error: "audio-capture" });
	await assert.rejects(opening, /microphone/i);
});

test("speech is queued with ids on a voice on the device, and each says when it is spoken", async () => {
	const { engine, events, rec, f } = await started();
	events.length = 0;
	const a = engine.speak("One.");
	const b = engine.speak("Two.");
	assert.notEqual(a, b);
	assert.deepEqual(
		f.spoken.slice(1).map((u) => [u.text, u.voice]),
		[
			["One.", LOCAL],
			["Two.", LOCAL],
		],
	);
	assert.equal(engine.speaking(), true);
	f.spoken[1].onend?.();
	assert.equal(engine.speaking(), true);
	f.spoken[2].onend?.();
	assert.equal(engine.speaking(), false);
	assert.deepEqual(events, [
		{ kind: "spoken", id: a },
		{ kind: "spoken", id: b },
	]);
	assert.equal(rec.stopped, 0, "listening goes on while speaking, so the owner can talk over it");
});

test("hush stops speech at once and drops the queue without spoken events", async () => {
	const { engine, events, f } = await started();
	events.length = 0;
	engine.speak("One.");
	engine.speak("Two.");
	engine.hush();
	assert.equal(f.cancels(), 1);
	assert.equal(engine.speaking(), false);
	f.spoken[1].onerror?.({ error: "interrupted" });
	f.spoken[2].onend?.();
	assert.deepEqual(events, []);
});

test("close stops listening and speech, and listening does not start again", async () => {
	const { engine, rec, f } = await started();
	engine.speak("One.");
	engine.close();
	assert.equal(rec.stopped, 1);
	assert.equal(f.cancels(), 1);
	assert.equal(engine.speaking(), false);
	rec.onend?.();
	assert.equal(rec.started, 1);
});

test("hearsOnDevice is true only where recognition can stay on the device", () => {
	assert.equal(hearsOnDevice({ SpeechRecognition: LocalRec }), true);
	assert.equal(hearsOnDevice({ webkitSpeechRecognition: ServerRec }), false);
	assert.equal(hearsOnDevice({}), false);
});

test("a hear-only engine starts with no voice on the device and never speaks", async () => {
	const f = fakeWindow({ voices: [CLOUD] });
	const events: unknown[] = [];
	const engine = browserEngine(f.win, { speak: false });
	const opening = engine.start((e) => events.push(e));
	await settle();
	f.recs[0].onstart?.();
	await opening;
	assert.deepEqual(events, [{ kind: "ready" }]);
	assert.equal(f.spoken.length, 0);
});

test("words still interim when the browser stops listening are given as final, not lost on the restart", async () => {
	const { events, rec, f } = await started();
	events.length = 0;
	rec.hear("open the settings", true);
	rec.hear("and the", false);
	rec.onend?.();
	f.wait(1000);
	assert.deepEqual(events.filter((e) => e.kind === "turn"), [{ kind: "turn", text: "open the settings" }, { kind: "turn", text: "and the" }], "each given once");
	assert.equal(rec.started, 2);
});

test("a speak-only engine needs no recognition: it is ready at once and speaks on the device", async () => {
	const f = fakeWindow();
	// Safari, Firefox and the iPhone app: no recognition that stays on the device.
	const win = { ...f.win, SpeechRecognition: undefined };
	const events: unknown[] = [];
	const engine = browserEngine(win, { hear: false });
	await engine.start((e) => events.push(e));
	assert.equal(f.recs.length, 0);
	assert.deepEqual(events, [{ kind: "ready" }]);
	const id = engine.speak("Done.");
	assert.deepEqual(
		f.spoken.map((u) => [u.text, u.voice]),
		[
			["", LOCAL],
			["Done.", LOCAL],
		],
	);
	f.spoken[1].onend?.();
	assert.deepEqual(events, [{ kind: "ready" }, { kind: "spoken", id }]);
	engine.close();
	assert.equal(f.cancels(), 1);
});

/** Dictation through the browser's own recognition, any kind, on a fake window; returns its states and recognizer. */
async function dictating(f = fakeWindow({ cloud: true })) {
	const states: DictationState[] = [];
	const d = new Dictation({ engine: () => browserDictation(f.win), onState: (s) => states.push(s) });
	const opening = d.start();
	await settle();
	const rec = f.recs[f.recs.length - 1];
	rec.onstart?.();
	await opening;
	return { d, states, rec, f, last: () => states[states.length - 1] };
}

test("dictation listens with any recognition the browser has, continuously with interim words in the owner's language", async () => {
	const { rec, f, last } = await dictating();
	assert.deepEqual(f.asked, []);
	assert.equal(rec.processLocally, undefined);
	assert.equal(rec.continuous, true);
	assert.equal(rec.interimResults, true);
	assert.equal(rec.lang, "en-GB");
	assert.equal(last().phase, "recording");
	assert.equal(f.spoken.length, 0);
});

test("dictated words show as they are recognised, and finish gives every final and interim word", async () => {
	const { d, rec, last } = await dictating();
	rec.hear("fix the", false);
	assert.deepEqual([last().text, last().draft], ["", "fix the"]);
	rec.hear("fix the parser", true);
	assert.deepEqual([last().text, last().draft], ["fix the parser", ""]);
	rec.hear("and run", false);
	assert.deepEqual([last().text, last().draft], ["fix the parser", "and run"]);
	assert.equal(await d.finish(), "fix the parser and run");
	assert.equal(rec.stopped, 1);
});

test("dictation without the microphone allowed says so in plain words", async () => {
	const { rec, last } = await dictating();
	rec.onerror?.({ error: "not-allowed" });
	assert.equal(last().error, "Allow the microphone to dictate");
});

test("dictation in a browser with no speech recognition (Firefox) points to a speech server", async () => {
	const f = fakeWindow();
	delete (f.win as { SpeechRecognition?: unknown }).SpeechRecognition;
	await assert.rejects(browserDictation(f.win).start(() => {}), { message: "This browser has no built-in dictation; set up a speech server in Settings > Connectors > Speech" });
});

test("recognizes is true for any speech recognition, on the device or not", () => {
	assert.equal(recognizes({ webkitSpeechRecognition: ServerRec }), true);
	assert.equal(recognizes({ SpeechRecognition: LocalRec }), true);
	assert.equal(recognizes({}), false);
});
