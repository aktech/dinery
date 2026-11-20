// Settings > Connectors > Speech: the fleet's local speech engines. One
// machine's dined talks to them on its own network; there are no keys, and
// the audio never leaves that network (docs/voice.md).

import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { ConfirmButton } from "./confirm";
import { ServiceLogo } from "./logos/logo";
import { inPlainWords } from "./machine-error";
import { SettingsCard, Status } from "./settings-row";
import type { MachineInfo, VoiceStatus } from "./types";
import { Button, Icon, toast } from "./ui";
import { checkText, END_OF_TURN_MAX_MS, END_OF_TURN_MIN_MS, LISTEN_APIS, machineChoices, SPEAK_APIS, speaksOnServer, takesModel, speechDraft, speechOffRequest, speechProblem, speechSetRequest, speechStatusText, type SpeechDraft } from "./voice-settings-view";

export function VoiceConnector({ dine, machine }: { dine: Dine; machine: MachineInfo }) {
	const [s, setS] = useState<VoiceStatus | null>(null);
	const [d, setD] = useState<SpeechDraft | null>(null);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [checked, setChecked] = useState<{ ok: boolean; text: string } | null>(null);
	const load = async () => {
		const r = await dine.request(machine, { op: "voice_get" });
		if (r.result === "error") throw new Error(r.message);
		if (r.result !== "voice") throw new Error("unexpected reply");
		setS(r.voice);
		setD(speechDraft(r.voice, machine.id));
	};
	useEffect(() => {
		load().catch((e) => setError(inPlainWords(e instanceof Error ? e.message : String(e), machine.name)));
	}, [machine.id]);
	const send = async (req: ReturnType<typeof speechOffRequest>, said: string) => {
		setBusy(true);
		setError(null);
		setChecked(null);
		try {
			const r = await dine.request(machine, req);
			if (r.result === "error") throw new Error(r.message);
			toast(said);
			await load();
		} catch (e) {
			setError(inPlainWords(e instanceof Error ? e.message : String(e), machine.name));
		} finally {
			setBusy(false);
		}
	};
	// The check runs where the engines are reached: the kept settings' machine.
	const check = async () => {
		const via = s?.settings ? dine.states.get(s.settings.machine || dine.controlPlane || machine.id)?.machine : undefined;
		if (!via) return setChecked({ ok: false, text: "The machine that reaches the engines is not in the fleet" });
		setBusy(true);
		setChecked(null);
		try {
			const r = await dine.request(via, { op: "voice_check" });
			if (r.result === "error") throw new Error(r.message);
			if (r.result !== "voice_check") throw new Error("unexpected reply");
			setChecked({ ok: true, text: checkText(r.check) });
		} catch (e) {
			setChecked({ ok: false, text: inPlainWords(e instanceof Error ? e.message : String(e), via.name) });
		} finally {
			setBusy(false);
		}
	};
	const status = s ? speechStatusText(s) : null;
	const on = status?.tone === "ok";
	const ro = !s?.editable;
	const id = (f: string) => `speech-${f}-${machine.id}`;
	const at = d ? `${((d.endOfTurnMs - END_OF_TURN_MIN_MS) / (END_OF_TURN_MAX_MS - END_OF_TURN_MIN_MS)) * 100}%` : "0%";
	const why = d ? speechProblem(d) : "Not loaded";
	return (
		<SettingsCard
			mark={<ServiceLogo kind="mic" />}
			title="Speech"
			summary="Talk to agents and hear them answer, on your own machines"
			status={status ? <Status tone={status.tone}>{status.text}</Status> : <Status tone="off">Not loaded</Status>}
			remember={{ page: "connectors", group: "speech" }}
		>
			<div class="scard-pad">
				<p class="hint">
					With nothing installed, the browser hears and speaks on the device where it can (Chrome 139 or later hears; Safari, Firefox and the iPhone app do not). For every browser and the iPhone app, run any OpenAI-compatible speech server on your own network (speaches, whisper.cpp server, Kokoro-FastAPI) and give its address here, like <code>http://10.0.0.20:8000/v1</code>.
				</p>
				<p class="hint">
					Speech runs on your own machines: the audio never leaves your network and is never stored. To hear, any server with an OpenAI-compatible <code>/v1/audio/transcriptions</code> works (whisper.cpp server, faster-whisper or speaches, Parakeet); to speak, Pocket TTS, Piper's own server or any with <code>/v1/audio/speech</code> (Kokoro-FastAPI, XTTS, F5-TTS, Orpheus). Setup: docs/voice.md.
				</p>
				{error && (
					<p class="error-text" role="alert">
						{error}
					</p>
				)}
				{s && d && ro && <p class="hint">Only an owner changes these.</p>}
				{s && d && (
					<form
						class="panel conn-picker"
						onSubmit={(e) => {
							e.preventDefault();
							if (!ro && !why) void send(speechSetRequest(d), on ? "Saved the speech settings" : "Speech is set up");
						}}
					>
						<fieldset class="speech-fields" disabled={ro || busy}>
							<div class="field">
								<label for={id("machine")}>Machine that reaches the engines</label>
								<select id={id("machine")} class="input" value={d.machine} onChange={(e) => setD({ ...d, machine: e.currentTarget.value })}>
									{machineChoices([...dine.states.values()].map((x) => x.machine), d.machine).map((m) => (
										<option key={m.id} value={m.id}>
											{m.name}
										</option>
									))}
								</select>
							</div>
							<h3 class="panel-title">Speech to text</h3>
							<div class="field">
								<label for={id("listen-api")}>Kind</label>
								<select id={id("listen-api")} class="input" value={d.listen.api} onChange={(e) => setD({ ...d, listen: { ...d.listen, api: e.currentTarget.value as SpeechDraft["listen"]["api"] } })}>
									{LISTEN_APIS.map((a) => (
										<option key={a.id} value={a.id}>
											{a.label}
										</option>
									))}
								</select>
							</div>
{d.listen.api !== "browser" && (
							<>
							<div class="field">
								<label for={id("listen-url")}>Address</label>
								<input id={id("listen-url")} class="input mono" type="url" placeholder="http://10.0.0.20:8000/v1" autoCapitalize="off" spellcheck={false} value={d.listen.url} onInput={(e) => setD({ ...d, listen: { ...d.listen, url: e.currentTarget.value } })} />
							</div>
							<div class="field">
								<label for={id("listen-model")}>Model</label>
								<input id={id("listen-model")} class="input mono" placeholder="Systran/faster-whisper-small" autoCapitalize="off" spellcheck={false} value={d.listen.model} onInput={(e) => setD({ ...d, listen: { ...d.listen, model: e.currentTarget.value } })} />
							</div>
							<div class="field">
								<label for={id("listen-lang")}>Language (optional)</label>
								<input id={id("listen-lang")} class="input mono" placeholder="en" autoCapitalize="off" spellcheck={false} value={d.listen.language} onInput={(e) => setD({ ...d, listen: { ...d.listen, language: e.currentTarget.value } })} />
							</div>
							</>
							)}
							<h3 class="panel-title">Text to speech</h3>
							<div class="field">
								<label for={id("speak-api")}>Kind</label>
								<select id={id("speak-api")} class="input" value={d.speak.api} onChange={(e) => setD({ ...d, speak: { ...d.speak, api: e.currentTarget.value as SpeechDraft["speak"]["api"] } })}>
									{SPEAK_APIS.map((a) => (
										<option key={a.id} value={a.id}>
											{a.label}
										</option>
									))}
								</select>
							</div>
							{speaksOnServer(d.speak.api) && (
							<>
							<div class="field">
								<label for={id("speak-url")}>Address</label>
								<input id={id("speak-url")} class="input mono" type="url" placeholder="http://10.0.0.20:8095" autoCapitalize="off" spellcheck={false} value={d.speak.url} onInput={(e) => setD({ ...d, speak: { ...d.speak, url: e.currentTarget.value } })} />
							</div>
							{takesModel(d.speak.api) && (
								<div class="field">
									<label for={id("speak-model")}>Model</label>
									<input id={id("speak-model")} class="input mono" placeholder="kokoro" autoCapitalize="off" spellcheck={false} value={d.speak.model} onInput={(e) => setD({ ...d, speak: { ...d.speak, model: e.currentTarget.value } })} />
								</div>
							)}
							<div class="field">
								<label for={id("speak-voice")}>Default voice</label>
								<input id={id("speak-voice")} class="input mono" placeholder="alba" autoCapitalize="off" spellcheck={false} value={d.speak.voice} onInput={(e) => setD({ ...d, speak: { ...d.speak, voice: e.currentTarget.value } })} />
							</div>
							</>
							)}
							<div class="field">
								<label for={id("eot")}>Silence that ends a turn: {d.endOfTurnMs} ms</label>
								<div class="resize-track" style={{ "--at": at }}>
									<span class="resize-rail" aria-hidden="true" />
									<span class="resize-fill" aria-hidden="true" style={{ width: at }} />
									<input id={id("eot")} class="resize-range" type="range" min={END_OF_TURN_MIN_MS} max={END_OF_TURN_MAX_MS} step={50} value={d.endOfTurnMs} aria-valuetext={`${d.endOfTurnMs} milliseconds`} onInput={(e) => setD({ ...d, endOfTurnMs: Number(e.currentTarget.value) })} />
								</div>
								<p class="hint">Lower answers sooner, higher waits through pauses.</p>
							</div>
						</fieldset>
						{checked && (
							<p class={checked.ok ? "hint" : "error-text"} role={checked.ok ? "status" : "alert"}>
								{checked.text}
							</p>
						)}
						{(on || !ro) && (
							<div class="panel-actions">
								{!ro && (
									<Button type="submit" class="btn-primary" icon={Icon.save} busy={busy} why={why ?? undefined}>
										Save
									</Button>
								)}
								{on && s?.settings && speaksOnServer(s.settings.speak.api) && (
									<Button class="btn-quiet" busy={busy} title="Speaks a sentence with the saved engines and hears it back" onClick={() => void check()}>
										Check
									</Button>
								)}
								{on && !ro && <ConfirmButton class="btn-quiet" disabled={busy} label="Turn off speech" title="Forgets the speech settings" confirm="Turn off?" icon={Icon.trash} onConfirm={() => void send(speechOffRequest(), "Speech is off")} />}
							</div>
						)}
					</form>
				)}
			</div>
		</SettingsCard>
	);
}
