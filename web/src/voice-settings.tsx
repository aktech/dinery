// Settings, Voice: the voice that reads agents' replies to the signed-in
// person, a different one per agent if they like, and a spoken preview of
// each voice the speech engine offers. Kept per person on the control plane.

import type { Dine } from "./dine";
import { Combobox } from "./combobox";
import type { MachineInfo } from "./types";
import { Button, Icon } from "./ui";
import { SPEAKERS } from "./voice-start";
import { SettingsRow, SettingsRows, ToggleRow } from "./settings-row";
import { useState } from "preact/hooks";
import { PreviewButton, useVoiceChoices, voiceName, voiceOptions } from "./voice-picker";
import { byLanguage, setSpeakProgress, setTurnOptions, speakProgress, turnOptions, withAgent, withDefault } from "./voice-prefs";
import type { TurnOptions } from "./voice-turns";

/** The pauses that can end a turn, in milliseconds. */
const PAUSES = [800, 1000, 1200, 1500, 2000, 2500, 3000];

/** What the app calls agent `id`: its sandbox's name, else the id. */
function agentLabel(dine: Dine, id: string): string {
	for (const s of dine.states.values())
		for (const w of s.workspaces) {
			const i = w.agents.findIndex((a) => a.id === id);
			if (i >= 0) return w.agents.length > 1 ? `${w.name}, agent ${i + 1}` : w.name;
		}
	return id;
}

export function VoiceSection({ dine, machine }: { dine: Dine; machine: MachineInfo }) {
	const c = useVoiceChoices(dine, machine);
	const [progress, setProgress] = useState(speakProgress);
	const [turns, setTurns] = useState(turnOptions);
	const saveTurns = (t: TurnOptions) => {
		setTurnOptions(t);
		setTurns(turnOptions());
	};
	if (!c.status) return c.error ? <p class="hint">{c.error}</p> : <p class="hint">Loading.</p>;
	if (!c.status.settings) return <p class="hint">Voice is turned off. An owner turns it on in Settings &gt; Connectors &gt; Speech.</p>;
	const fleet = c.fleetDefault ?? "";
	const agents = Object.entries(c.prefs.agents);
	const set = c.status.settings;
	const served = set.machine || dine.controlPlane || "";
	return (
		<>
			{c.error && <p class="hint" role="alert">{c.error}</p>}
			<p class="hint voice-engines">
				{set.speak.api === "browser" ? <>Speaks in this browser, on the device</> : <>Speaks with {SPEAKERS[set.speak.api]} at <code>{set.speak.url}</code></>}; hears {set.listen ? <>with <code>{set.listen.url}</code></> : "in this browser, on the device"}. Served by {dine.states.get(served)?.machine.name ?? "the control plane"}. Owners change them in Settings &gt; Connectors &gt; Speech.
			</p>
			<div class="field">
				<label for="voice-default">Your voice</label>
				<Combobox id="voice-default" value={c.prefs.default_voice ?? ""} disabled={c.busy} options={voiceOptions(c.voices, { value: "", label: `The fleet's default (${voiceName(c.voices, fleet)})` })} onChange={(v) => c.save(withDefault(c.prefs, v || null))} />
				<p class="hint">Every agent speaks to you in this voice unless you give it its own below. Your choice follows you to every device.</p>
			</div>
			<SettingsRows label="When your turn ends">
				<ToggleRow type="radio" name="voice-turns" mark={<span class="row-icon"><Icon.voice size={18} /></span>} title="After a pause" detail="Talk as long as you like; your words are sent as one message once you stop talking for the pause below. The bar counts down, and Send now sends at once. Kept on this device." checked={turns.mode === "auto"} onChange={() => saveTurns({ ...turns, mode: "auto" })} />
				<ToggleRow type="radio" name="voice-turns" mark={<span class="row-icon"><Icon.mic size={18} /></span>} title="Push to talk" detail="Hold the talk button on the voice bar (or Space on it) while you speak; letting go sends. Nothing is heard otherwise." checked={turns.mode === "push"} onChange={() => saveTurns({ ...turns, mode: "push" })} />
			</SettingsRows>
			{turns.mode === "auto" && (
				<div class="field">
					<label for="voice-pause">Pause that ends your turn</label>
					<select id="voice-pause" class="input" value={String(turns.pauseMs)} onChange={(e) => saveTurns({ ...turns, pauseMs: Number(e.currentTarget.value) })}>
						{[...new Set([...PAUSES, turns.pauseMs])].sort((a, b) => a - b).map((ms) => (
							<option key={ms} value={String(ms)}>
								{ms / 1000} s{ms === 1200 ? " (default)" : ""}
							</option>
						))}
					</select>
					<p class="hint">A turn that ends on "and", "but", "so" or a comma waits 1.5 s more. Takes effect the next time you start voice.</p>
				</div>
			)}
			<SettingsRows label="While an agent works">
				<ToggleRow mark={<span class="row-icon"><Icon.voice size={18} /></span>} title="Speak progress" detail={`Now and then, at most every 20 seconds, say what the agent is doing, like "Still working, running cargo test". Off: you hear only its replies. Kept on this device.`} aria-label="Speak progress" checked={progress} onChange={() => { setSpeakProgress(!progress); setProgress(!progress); }} />
			</SettingsRows>

			<h2>Agents with their own voice</h2>
			{agents.length === 0 ? (
				<p class="hint">None yet: every agent speaks in your voice.</p>
			) : (
				<SettingsRows label="Agents with their own voice">
					{agents.map(([id, voice]) => (
						<SettingsRow
							key={id}
							mark={<Icon.bot size={18} />}
							title={agentLabel(dine, id)}
							actions={
								<Button class="btn-quiet" icon={Icon.close} disabled={c.busy} onClick={() => c.save(withAgent(c.prefs, id, null))} aria-label={`Use your voice for ${agentLabel(dine, id)}`}>
									Clear
								</Button>
							}
						>
							{voiceName(c.voices, voice)}
						</SettingsRow>
					))}
				</SettingsRows>
			)}

			<h2>Voices</h2>
			{c.voices.length === 0 ? (
				<p class="hint">The speech engine has not listed its voices yet.</p>
			) : (
				byLanguage(c.voices).map((g) => (
					<div key={g.language ?? ""}>
						{g.language && <h3>{g.language}</h3>}
						<SettingsRows label={g.language ? `${g.language} voices` : "Voices"}>
							{g.voices.map((v) => (
								<SettingsRow key={v.id} mark={<Icon.voice size={18} />} title={v.name} actions={<PreviewButton c={c} voice={v.id} name={v.name} />}>
									{v.note}
								</SettingsRow>
							))}
						</SettingsRows>
					</div>
				))
			)}
		</>
	);
}
