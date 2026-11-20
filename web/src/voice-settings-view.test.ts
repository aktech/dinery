import { test } from "node:test";
import assert from "node:assert/strict";
import { checkText, localUrlProblem, machineChoices, speechDraft, speechOffRequest, speechProblem, speechSetRequest, speechStatusText } from "./voice-settings-view.ts";
import type { VoiceSettings, VoiceStatus } from "./types";

const prefs = { default_voice: null, agents: {} };
const kept: VoiceSettings = {
	machine: "m-home",
	listen: { api: "transcriptions", url: "http://10.0.0.20:8000/v1", model: "whisper-small", language: "en" },
	speak: { api: "speech", url: "http://tts.lan:8880/v1", model: "kokoro", voice: "af_heart" },
	end_of_turn_ms: 800,
};
const off: VoiceStatus = { settings: null, editable: true, prefs };
const on: VoiceStatus = { settings: kept, editable: true, prefs };

test("speech is on once settings are kept", () => {
	assert.deepEqual(speechStatusText(on), { tone: "ok", text: "On" });
	assert.deepEqual(speechStatusText(off), { tone: "off", text: "Not set up" });
});

test("the form starts from what is kept, else the browser hearing and speaking, the given machine and 500 ms", () => {
	const d = speechDraft(on, "m-x");
	assert.equal(d.machine, "m-home");
	assert.equal(d.listen.language, "en");
	assert.equal(d.endOfTurnMs, 800);
	const fresh = speechDraft(off, "m-x");
	assert.equal(fresh.machine, "m-x");
	assert.equal(fresh.listen.api, "browser");
	assert.deepEqual(fresh.speak, { api: "browser", url: "", model: "", voice: "" });
	assert.equal(fresh.listen.url, "");
	assert.equal(fresh.endOfTurnMs, 500);
	assert.equal(speechDraft({ ...on, settings: { ...kept, end_of_turn_ms: null, listen: { ...kept.listen!, language: null } } }, "m-x").listen.language, "");
});

test("with the browser hearing, no speech-to-text server is needed and none is saved", () => {
	const d = { ...speechDraft(off, "m-x"), listen: { api: "browser" as const, url: "", model: "", language: "" } };
	assert.equal(speechProblem(d), null);
	assert.equal(speechSetRequest(d).settings?.listen, null);
});

test("with the browser speaking, no text-to-speech server, address or voice is needed and none is saved", () => {
	const d = speechDraft(off, "m-x");
	assert.equal(speechProblem(d), null);
	assert.deepEqual(speechSetRequest({ ...d, speak: { api: "browser", url: " http://10.0.0.20:8095 ", model: "kokoro", voice: "alba" } }).settings?.speak, { api: "browser", url: "", model: "", voice: "" });
	// Picking a server from there asks for its address.
	assert.match(speechProblem({ ...d, speak: { ...d.speak, api: "speech" } }) ?? "", /text to speech/i);
});

test("an engine's address is http(s) on this machine, a private network or a .local or .lan name", () => {
	for (const ok of ["http://127.0.0.1:8000/v1", "http://localhost:8000", "https://10.1.2.3/v1", "http://172.16.0.9", "http://172.31.255.1", "http://192.168.1.20:8000/v1", "http://[::1]:8000", "http://[fd12::5]:8880/v1", "http://whisper.local:9000", "https://tts.lan/v1"]) assert.equal(localUrlProblem(ok), null, ok);
	assert.match(localUrlProblem("") ?? "", /address/);
	assert.match(localUrlProblem("not a url") ?? "", /address/);
	assert.match(localUrlProblem("ftp://192.168.1.2") ?? "", /http/);
	for (const bad of ["https://api.openai.com/v1", "http://8.8.8.8", "http://172.32.0.1", "http://192.169.1.1", "http://[2001:db8::1]", "http://evil.lan.example.com", "http://11.0.0.1"]) assert.match(localUrlProblem(bad) ?? "", /your own network/, bad);
});

test("the form says what is missing before it can be saved", () => {
	const d = speechDraft(on, "m-x");
	assert.equal(speechProblem(d), null);
	assert.match(speechProblem({ ...d, machine: "" }) ?? "", /machine/);
	assert.match(speechProblem({ ...d, listen: { ...d.listen, url: "https://api.example.com" } }) ?? "", /speech to text.*your own network/i);
	assert.match(speechProblem({ ...d, listen: { ...d.listen, model: " " } }) ?? "", /model/);
	assert.match(speechProblem({ ...d, speak: { ...d.speak, url: "" } }) ?? "", /text to speech/i);
	assert.match(speechProblem({ ...d, speak: { ...d.speak, voice: "" } }) ?? "", /voice/);
});

test("saving sends the trimmed settings, an empty language as none", () => {
	const d = speechDraft(on, "m-x");
	assert.deepEqual(speechSetRequest({ ...d, listen: { ...d.listen, url: " http://10.0.0.20:8000/v1 ", language: " " } }), {
		op: "voice_set",
		settings: { ...kept, listen: { ...kept.listen!, language: null } },
	});
});

test("Pocket TTS takes no model, so none is sent for it", () => {
	const d = speechDraft(on, "m-x");
	assert.equal(speechSetRequest({ ...d, speak: { ...d.speak, api: "pocket_tts", model: "kokoro" } }).settings?.speak.model, "");
	assert.equal(speechSetRequest(d).settings?.speak.model, "kokoro");
});

test("a check reads as plain sentences", () => {
	assert.equal(checkText({ speak_first_ms: 180, speak_total_ms: 900, audio_ms: 2400 }), "First audio after 180 ms; all 2.4 s of it after 900 ms.");
	assert.equal(checkText({ speak_first_ms: 180, speak_total_ms: 900, audio_ms: 2400, listen_ms: 310, heard: "Hello from dine." }), 'First audio after 180 ms; all 2.4 s of it after 900 ms. Heard back in 310 ms: "Hello from dine."');
	assert.equal(checkText({ speak_first_ms: 180, speak_total_ms: 900, audio_ms: 2400, listen_ms: 310, heard: " " }), "First audio after 180 ms; all 2.4 s of it after 900 ms. Heard back nothing in 310 ms.");
});

test("turning speech off sends no settings", () => {
	assert.deepEqual(speechOffRequest(), { op: "voice_set", settings: null });
});

test("the kept machine is offered even when it is not in the list", () => {
	const ms = [{ id: "m-a", name: "a", relay: "" }];
	assert.deepEqual(machineChoices(ms, "m-a"), [{ id: "m-a", name: "a" }]);
	assert.deepEqual(machineChoices(ms, "m-gone"), [{ id: "m-a", name: "a" }, { id: "m-gone", name: "m-gone" }]);
	assert.deepEqual(machineChoices(ms, ""), [{ id: "m-a", name: "a" }]);
});
