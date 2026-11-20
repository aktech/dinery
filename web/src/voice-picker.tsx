// Choosing the voice that speaks (docs/voice.md): what Settings > Voice and
// the one-agent picker share. The person's choices are read and kept on the
// control plane (any machine passes them on); the voices and their spoken
// previews come from the speech engine on the machine the settings name.

import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { Combobox, type Option } from "./combobox";
import { inPlainWords } from "./machine-error";
import type { MachineInfo, Response, VoiceInfo, VoicePrefs, VoiceStatus } from "./types";
import { Button, Icon } from "./ui";
import { byLanguage, decodePcm16, NO_PREFS, PREVIEW_RATE, voiceFor, withAgent } from "./voice-prefs";

function fail(r: Response): never {
	throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

let audio: AudioContext | null = null;
let playing: AudioBufferSourceNode | null = null;

/** Plays base64 PCM16 at the engine's rate, stopping any preview under way. */
function play(b64: string): Promise<void> {
	audio ??= new AudioContext();
	const samples = decodePcm16(b64);
	const buf = audio.createBuffer(1, Math.max(1, samples.length), PREVIEW_RATE);
	buf.copyToChannel(samples, 0);
	playing?.stop();
	const src = audio.createBufferSource();
	src.buffer = buf;
	src.connect(audio.destination);
	playing = src;
	return audio.resume().then(
		() =>
			new Promise((done) => {
				src.onended = () => done();
				src.start();
			}),
	);
}

export interface VoiceChoices {
	status: VoiceStatus | null;
	prefs: VoicePrefs;
	/** The speech engine's voices; empty until it answers. */
	voices: VoiceInfo[];
	/** The fleet's default voice, once voice is set up. */
	fleetDefault: string | null;
	error: string | null;
	busy: boolean;
	/** The voice whose preview is being fetched or played. */
	previewing: string | null;
	save(prefs: VoicePrefs): Promise<void>;
	preview(voice: string): Promise<void>;
}

/** The person's voice choices, asked of `via` (any machine of the fleet). */
export function useVoiceChoices(dine: Dine, via: MachineInfo | undefined): VoiceChoices {
	const [status, setStatus] = useState<VoiceStatus | null>(null);
	const [prefs, setPrefs] = useState<VoicePrefs>(NO_PREFS);
	const [voices, setVoices] = useState<VoiceInfo[]>([]);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	const [previewing, setPreviewing] = useState<string | null>(null);
	const settings = status?.settings ?? null;
	// The machine that runs the speech engines answers for voices and previews.
	const speech = settings ? [...dine.states.values()].find((s) => s.machine.id === (settings.machine || dine.controlPlane || via?.id)) : undefined;
	const speechOnline = speech?.link === "online";

	useEffect(() => {
		if (!via) return;
		dine.request(via, { op: "voice_get" }).then(
			(r) => {
				if (r.result !== "voice") fail(r);
				setStatus(r.voice);
				setPrefs(r.voice.prefs ?? NO_PREFS);
				setError(null);
			},
			(e) => setError(inPlainWords(message(e), via.name)),
		).catch((e) => setError(inPlainWords(message(e), via.name)));
	}, [via?.id]);

	useEffect(() => {
		if (!speech || !speechOnline) return;
		dine.request(speech.machine, { op: "voice_voices" }).then(
			(r) => {
				if (r.result !== "voice_voices") fail(r);
				setVoices(r.voices);
			},
			(e) => setError(inPlainWords(message(e), speech.machine.name)),
		).catch((e) => setError(inPlainWords(message(e), speech.machine.name)));
	}, [speech?.machine.id, speechOnline]);

	useEffect(() => {
		if (settings && speech && !speechOnline) setError(`${speech.machine.name}, which runs the speech engines, is offline. Voices show once it answers.`);
	}, [settings?.machine, speechOnline]);

	return {
		status,
		prefs,
		voices,
		fleetDefault: settings?.speak.voice ?? null,
		error,
		busy,
		previewing,
		async save(next) {
			if (!via) return;
			setBusy(true);
			try {
				const r = await dine.request(via, { op: "voice_prefs_set", prefs: next });
				if (r.result !== "ok") fail(r);
				setPrefs(next);
				setError(null);
			} catch (e) {
				setError(inPlainWords(message(e), via.name));
			} finally {
				setBusy(false);
			}
		},
		async preview(voice) {
			if (!speech) return;
			setPreviewing(voice);
			try {
				const r = await dine.request(speech.machine, { op: "voice_preview", voice });
				if (r.result !== "voice_preview") fail(r);
				await play(r.audio);
			} catch (e) {
				setError(inPlainWords(message(e), speech.machine.name));
			} finally {
				setPreviewing((v) => (v === voice ? null : v));
			}
		},
	};
}

/** A voice's name as the engine gives it, else its id. */
export function voiceName(voices: VoiceInfo[], id: string): string {
	return voices.find((v) => v.id === id)?.name ?? id;
}

/** The engine's voices as dropdown options by language, after `first` (a choice that sets nothing). */
export function voiceOptions(voices: VoiceInfo[], first?: Option): Option[] {
	const grouped = byLanguage(voices).flatMap((g) => g.voices.map((v) => ({ value: v.id, label: v.name, detail: v.note ?? undefined, group: g.language ?? undefined })));
	return [...(first ? [first] : []), ...grouped];
}

/** The button that plays a voice's preview. */
export function PreviewButton({ c, voice, name }: { c: VoiceChoices; voice: string; name: string }) {
	return (
		<Button class="btn-quiet" icon={Icon.play} busy={c.previewing === voice} onClick={() => c.preview(voice)} aria-label={`Play a preview of ${name}`} why={c.voices.length ? null : "The speech engine has not answered yet"}>
			Play
		</Button>
	);
}

/** Which voice speaks for one agent, to the signed-in person. `machine` is the agent's; it passes the choice on to the control plane. */
export function VoicePicker({ dine, machine, agentId, onSaved }: { dine: Dine; machine: MachineInfo; agentId: string; onSaved?: (prefs: VoicePrefs) => void }) {
	const c = useVoiceChoices(dine, machine);
	if (!c.status) return c.error ? <p class="hint">{c.error}</p> : null;
	if (!c.status.settings) return <p class="hint">Voice is turned off. An owner turns it on in Settings &gt; Connectors &gt; Speech.</p>;
	const own = c.prefs.agents[agentId] ?? "";
	const fallback = c.prefs.default_voice ?? c.fleetDefault ?? "";
	const now = voiceFor(c.prefs, agentId, c.fleetDefault ?? "");
	const id = `voice-${agentId}`;
	return (
		<div class="field voice-picker">
			<label for={id}>Voice</label>
			<div class="voice-picker-row">
				<Combobox id={id} value={own} disabled={c.busy} options={voiceOptions(c.voices, { value: "", label: `Your default (${voiceName(c.voices, fallback)})` })} onChange={(v) => {
						const next = withAgent(c.prefs, agentId, v || null);
						void c.save(next).then(() => onSaved?.(next));
					}} />
				{now && <PreviewButton c={c} voice={now} name={voiceName(c.voices, now)} />}
			</div>
			{c.error && <p class="hint">{c.error}</p>}
		</div>
	);
}
