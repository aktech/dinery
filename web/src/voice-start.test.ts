import { test } from "node:test";
import assert from "node:assert/strict";
import { dictationChoice, hybridEngine, micWords, speakerName, speechErrorText, voiceBlocker, voiceEngine, voicePlan } from "./voice-start.ts";
import type { EngineEvent, VoiceEngine } from "./voice-engine";
import type { VoiceSettings } from "./types";
import { demoConnectors } from "./demo-connectors.ts";

const kept: VoiceSettings = {
	machine: "m-home",
	listen: { api: "transcriptions", url: "http://10.0.0.2:8090/v1", model: "base.en", language: null },
	speak: { api: "speech", url: "http://10.0.0.2:8880/v1", model: "kokoro", voice: "af_heart" },
};

test("kept speech settings name the machine that talks to the servers, and a server hears", () => {
	assert.deepEqual(voicePlan(kept, "m-agent", "m-cp"), { machine: "m-home", browserHears: false, browserSpeaks: false });
});

test("the defaults are served by the control plane, not the agent's machine, and the browser hears", () => {
	assert.deepEqual(voicePlan({ ...kept, machine: "", listen: null }, "m-agent", "m-cp"), { machine: "m-cp", browserHears: true, browserSpeaks: false });
	const onDevice = { ...kept, machine: "", listen: null, speak: { api: "browser" as const, url: "", model: "", voice: "" } };
	assert.deepEqual(voicePlan(onDevice, "m-agent", "m-cp"), { machine: "m-cp", browserHears: true, browserSpeaks: true });
});

test("with no control plane known, the defaults are served by the agent's machine", () => {
	assert.equal(voicePlan({ ...kept, machine: "" }, "m-agent", null).machine, "m-agent");
});

test("voice an owner turned off says so", () => {
	assert.throws(() => voicePlan(null, "m-agent", "m-cp"), /turned voice off in Settings > Connectors > Speech/);
});

function fake(name: string) {
	const log: string[] = [];
	let on: (e: EngineEvent) => void = () => {};
	let busy = false;
	const e: VoiceEngine & { emit(ev: EngineEvent): void; log: string[]; busy(b: boolean): void } = {
		name,
		log,
		async start(l) {
			on = l;
			log.push("start");
		},
		speak(text) {
			log.push(`speak ${text}`);
			return 7;
		},
		hush() {
			log.push("hush");
		},
		speaking: () => busy,
		close() {
			log.push("close");
		},
		emit: (ev) => on(ev),
		busy: (b) => (busy = b),
	};
	return e;
}

test("a hybrid engine hears with one engine and speaks with the other", async () => {
	const ear = fake("ear");
	const mouth = fake("mouth");
	const seen: EngineEvent[] = [];
	const e = hybridEngine(ear, mouth);
	await e.start((ev) => seen.push(ev));
	assert.deepEqual([ear.log, mouth.log], [["start"], ["start"]]);
	assert.equal(e.speak("hello"), 7);
	assert.deepEqual(mouth.log, ["start", "speak hello"]);
	assert.deepEqual(ear.log, ["start"]);
	mouth.busy(true);
	assert.equal(e.speaking(), true);
	e.hush();
	assert.deepEqual(mouth.log.at(-1), "hush");
	ear.emit({ kind: "turn", text: "run the tests" });
	ear.emit({ kind: "spoken", id: 1 });
	mouth.emit({ kind: "spoken", id: 7 });
	mouth.emit({ kind: "partial", text: "ignored" });
	mouth.emit({ kind: "error", message: "speech server down" });
	assert.deepEqual(seen, [
		{ kind: "turn", text: "run the tests" },
		{ kind: "spoken", id: 7 },
		{ kind: "error", message: "speech server down" },
	]);
	e.close();
	assert.equal(ear.log.at(-1), "close");
	assert.equal(mouth.log.at(-1), "close");
});

test("a hybrid engine that cannot start one side lets the other go", async () => {
	const ear = fake("ear");
	const mouth = fake("mouth");
	mouth.start = async () => {
		throw new Error("no speech server");
	};
	await assert.rejects(hybridEngine(ear, mouth).start(() => {}), /no speech server/);
	assert.equal(ear.log.at(-1), "close");
});

test("a speech server the machine cannot reach is said in plain words: which machine, which address, how to fix it", () => {
	const raw = "could not speak: error sending request for url (http://10.0.0.20:8095/tts): client error (Connect): tcp connect error: deadline has elapsed";
	assert.equal(
		speechErrorText(raw, "machine-b"),
		"machine-b cannot reach the speech server at 10.0.0.20:8095. Allow machine-b through that server's firewall, or pick a machine on its network in Settings > Connectors > Speech.",
	);
	assert.match(speechErrorText("could not speak: error sending request for url (http://tts.lan:9000/tts): tcp connect error: Connection refused (os error 111)", "machine-a"), /^machine-a cannot reach the speech server at tts.lan:9000\./);
	assert.equal(speechErrorText("the microphone is blocked", "machine-b"), "the microphone is blocked");
	// On the machine itself there is no firewall to open: nothing serves speech there yet.
	assert.equal(
		speechErrorText("could not speak: error sending request for url (http://127.0.0.1:8095/tts): tcp connect error: Connection refused (os error 111)", "Laptop"),
		"Laptop has no speech server at 127.0.0.1:8095. Run scripts/speech/install.sh on Laptop (docs/speech-services.md), or set the speech servers in Settings > Connectors > Speech.",
	);
});

test("the bar names the engine that speaks and the machine it speaks through", () => {
	assert.equal(speakerName("pocket_tts", "alba", "machine-a"), "Pocket TTS (alba) through machine-a");
	assert.equal(speakerName("speech", "af_heart", "machine-b"), "Speech server (af_heart) through machine-b");
});

// What this device can do for voice, as voiceBlocker reads it.
const able = { secure: true, microphone: true, hearsOnDevice: true, inApp: false };

test("voice starts where the page can open the microphone and something hears", () => {
	assert.equal(voiceBlocker(able, { browserHears: true }), null);
	assert.equal(voiceBlocker({ ...able, hearsOnDevice: false }, { browserHears: false }), null);
});

test("a device that cannot recognize speech by itself is told how to point dine at any OpenAI-compatible speech server", () => {
	// iPhone (WebKit) has no on-device recognition the page can ask for.
	const why = voiceBlocker({ ...able, hearsOnDevice: false, inApp: true }, { browserHears: true });
	assert.match(why ?? "", /^This iPhone cannot recognize speech by itself/);
	assert.match(why ?? "", /any OpenAI-compatible speech server/);
	assert.match(why ?? "", /Settings > Connectors > Speech/);
	assert.match(why ?? "", /http:\/\/10\.0\.0\.20:8000\/v1/);
	// Safari and Firefox: Chrome 139 or later hears on the device.
	assert.match(voiceBlocker({ ...able, hearsOnDevice: false }, { browserHears: true }) ?? "", /^This browser cannot recognize speech by itself.*Chrome 139/);
});

test("the browser hears, speaks or both, and a speech server does the rest", () => {
	const made: string[] = [];
	const make = {
		browser: (o: { hear: boolean; speak: boolean }) => {
			made.push(`browser hear=${o.hear} speak=${o.speak}`);
			return fake(`browser ${o.hear ? "ear" : "mouth"}`);
		},
		server: () => {
			made.push("server");
			return fake("server");
		},
	};
	// Nothing set up: no stream to dined at all.
	assert.equal(voiceEngine({ browserHears: true, browserSpeaks: true }, make).name, "browser ear");
	assert.deepEqual(made.splice(0), ["browser hear=true speak=true"]);
	assert.match(voiceEngine({ browserHears: true, browserSpeaks: false }, make).name, /server · browser ear hears/);
	assert.deepEqual(made.splice(0), ["browser hear=true speak=false", "server"]);
	assert.match(voiceEngine({ browserHears: false, browserSpeaks: true }, make).name, /browser mouth · server hears/);
	assert.deepEqual(made.splice(0), ["server", "browser hear=false speak=true"]);
	assert.equal(voiceEngine({ browserHears: false, browserSpeaks: false }, make).name, "server");
	assert.deepEqual(made.splice(0), ["server"]);
});

test("the bar names the browser when it speaks", () => {
	assert.equal(speakerName("browser", "", "machine-a"), "This browser, on the device");
});

test("no microphone for the page says so, in the app's words or the browser's", () => {
	assert.match(voiceBlocker({ ...able, microphone: false }, { browserHears: false }) ?? "", /browser gives this page no microphone/);
	assert.match(voiceBlocker({ ...able, microphone: false, inApp: true }, { browserHears: false }) ?? "", /dinery app gives this page no microphone/);
	assert.match(voiceBlocker({ ...able, secure: false }, { browserHears: false }) ?? "", /https/);
});

test("a blocked microphone points to where to allow it", () => {
	const blocked = { name: "NotAllowedError" };
	assert.match(micWords(blocked, { inApp: true, microphone: true }), /iPhone's Settings, dinery, Microphone/);
	assert.match(micWords(blocked, { inApp: false, microphone: true }), /browser's settings/);
	assert.match(micWords({ name: "NotFoundError" }, { inApp: true, microphone: true }), /no microphone was found/);
	assert.match(micWords(new Error("boom"), { inApp: false, microphone: true }), /did not open: boom/);
});

// What this device can do for dictation: `recognizes` is any SpeechRecognition, on the device or not.
const dictates = { secure: true, recognizes: true, inApp: false };

test("dictation uses the speech server when one is set up, even where the browser could dictate", () => {
	assert.equal(dictationChoice(kept, dictates), "server");
	assert.equal(dictationChoice(kept, { ...dictates, recognizes: false }), "server");
});

test("with no speech server set up, or speech off, the browser dictates", () => {
	assert.equal(dictationChoice({ ...kept, listen: null }, dictates), "browser");
	assert.equal(dictationChoice(null, dictates), "browser");
});

test("the demo's own speech settings let the browser dictate", () => {
	(globalThis as { location?: unknown }).location ??= { origin: "https://example.com", search: "?demo=agents" };
	const r = demoConnectors({ op: "voice_get" });
	assert.equal(r?.result, "voice");
	assert.equal(dictationChoice(r?.result === "voice" ? r.voice.settings : null, dictates), "browser");
});

test("a browser with no speech recognition (Firefox) is told to set up a speech server", () => {
	assert.throws(() => dictationChoice(null, { ...dictates, recognizes: false }), {
		message: "This browser has no built-in dictation; set up a speech server in Settings > Connectors > Speech",
	});
});

test("a page over plain http keeps the https message", () => {
	assert.throws(() => dictationChoice(null, { ...dictates, secure: false }), /opened this page without https/);
});
