// Settings > Appearance: the theme, and how terminals draw text. The theme
// is this device's (theme.ts); the terminal's font, size, line height and
// ligatures are the person's, saved in the profile so they follow them to
// every device, unless this device keeps its own.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { MachineInfo } from "./types";
import { useMe, type Me } from "./use-me";
import { Combobox } from "./combobox";
import { Segmented } from "./segmented";
import { Fold } from "./fold";
import { ThemePicker } from "./theme-view";
import { inPlainWords } from "./machine-error";
import { DEFAULT_TYPE, FONTS, fontInfo, fontStack, LINE_HEIGHT, sameType, SIZE, terminalTypes, type FontId, type TermType } from "./terminal-type";
import { Button, Icon } from "./ui";
import { ToggleRow } from "./settings-row";
import { saveAgentClipboard, savedAgentClipboard, type AgentClipboard } from "./copy";
import { deviceStore } from "./theme";

/** Re-renders on every change to the terminal typography. */
function useTypes() {
	const t = terminalTypes();
	const [, tick] = useState(0);
	useEffect(() => t.subscribe(() => tick((n) => n + 1)), [t]);
	return t;
}

/** Reads the person's saved typography from the profile once a machine answers, app-wide. */
export function useTerminalTypeSync(dine: Dine, machine: MachineInfo | undefined, me: Me | null) {
	useEffect(() => {
		if (!machine || !me?.email) return;
		const email = me.email;
		void dine.request(machine, { op: "profile_get" }).then(
			(r) => r.result === "profile" && terminalTypes().adopt(r.profile.terminals?.[email]),
			() => {},
		);
	}, [machine?.id, me?.email]);
}

/** Saves the account's choice to the profile, once a slider rests. */
function useAccountSave(dine: Dine, machine: MachineInfo | undefined, email: string | null | undefined) {
	const [error, setError] = useState<string | null>(null);
	const timer = useRef<ReturnType<typeof setTimeout>>();
	useEffect(() => () => clearTimeout(timer.current), []);
	const save = (t: TermType | null) => {
		clearTimeout(timer.current);
		if (!machine || !email) return;
		timer.current = setTimeout(async () => {
			try {
				const r = await dine.request(machine, { op: "profile_update", change: { change: "set_terminal", user: email, terminal: t } });
				if (r.result !== "profile") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
				setError(null);
			} catch (e) {
				setError(inPlainWords(e instanceof Error ? e.message : String(e), machine.name));
			}
		}, 400);
	};
	return { save, error };
}

const LIGATURES = "=> != === -> <= >= :: |>";

export function Appearance({ dine }: { dine: Dine }) {
	return (
		<>
			<Fold title="Theme" icon={<Icon.palette size={16} />}>
				<div class="panel">
					<ThemePicker />
					<p class="hint">Only this phone or computer. System follows its light or dark setting.</p>
				</div>
			</Fold>
			<TerminalText dine={dine} />
			<AgentClipboardChoice />
		</>
	);
}

const CLIPBOARD_HINT: Record<AgentClipboard, string> = {
	select: "When you select text in an agent's terminal and it copies it, the copy lands at once. Anything else it sends waits behind a Copy button in the terminal's header.",
	ask: "What an agent sends to the clipboard waits behind a Copy button in the terminal's header for a few seconds.",
	never: "Agents cannot set the clipboard. Copy with Select and copy text in the terminal's header instead.",
};

/** What happens when an agent sets the clipboard (OSC 52): this device's choice. */
function AgentClipboardChoice() {
	const [v, setV] = useState(() => savedAgentClipboard(deviceStore));
	return (
		<Fold title="Clipboard" icon={<Icon.clipboard size={16} />}>
			<div class="panel">
				<div class="field">
					<span class="label">Clipboard from agents</span>
					<Segmented
						label="Clipboard from agents"
						value={v}
						onChange={(next) => {
							setV(next);
							saveAgentClipboard(deviceStore, next);
						}}
						options={[
							{ value: "select", label: "Copy when I select" },
							{ value: "ask", label: "Always ask" },
							{ value: "never", label: "Never" },
						]}
					/>
					<p class="hint">{CLIPBOARD_HINT[v]} Only this phone or computer.</p>
				</div>
			</div>
		</Fold>
	);
}

function TerminalText({ dine }: { dine: Dine }) {
	const types = useTypes();
	const online = [...dine.states.values()].find((s) => s.link === "online")?.machine;
	const me = useMe(dine, online);
	const { save, error } = useAccountSave(dine, online, me?.email);
	const scope: "account" | "device" = types.device() ? "device" : "account";
	const t = types.get();
	const font = fontInfo(t.font);
	const set = (next: TermType) => {
		if (scope === "device") return types.setDevice(next);
		types.setAccount(next);
		save(next);
	};
	// From the choice now, not this render's: two edits in one tick both keep.
	const edit = (patch: Partial<TermType>) => set({ ...types.get(), ...patch });
	const lineHeight = (t.line_height_pct / 100).toFixed(2);
	const synced = !!me?.email;
	return (
		<Fold title="Terminal text" icon={<Icon.terminal size={16} />}>
			<div class="panel appearance-term">
				<div class="field">
					<span class="label" id="term-scope-label">
						Applies to
					</span>
					<Segmented
						label="Applies to"
						value={scope}
						onChange={(v) => types.setDevice(v === "device" ? types.get() : null)}
						options={[
							{ value: "account", label: "Your account" },
							{ value: "device", label: "This device only" },
						]}
					/>
					<p class="hint">
						{scope === "device"
							? "This device keeps its own choice. Your account's choice still applies everywhere else."
							: synced
								? `Saved with your profile, so every device you sign in on uses it.`
								: "Saved in this browser. A device signed in with its key names no account to carry it to others."}
					</p>
				</div>

				<div class="field">
					<label for="term-font">Font</label>
					<Combobox id="term-font" value={t.font} options={FONTS.map((f) => ({ value: f.id, label: f.label }))} onChange={(v: FontId) => edit({ font: v })} />
				</div>

				<div class="term-preview" aria-label={`Preview in ${font.label}`} style={{ fontFamily: fontStack(t.font), fontSize: `${t.size}px`, lineHeight, fontVariantLigatures: t.ligatures ? "normal" : "none", fontFeatureSettings: t.ligatures ? "normal" : '"liga" 0, "calt" 0' }}>
					<span>{LIGATURES}</span>
					<span>{"╭─ build ──╮ ok 0 1 l I"}</span>
				</div>

				<Range id="term-size" label="Size" min={SIZE.min} max={SIZE.max} step={1} value={t.size} show={(v) => `${v} px`} onChange={(v) => edit({ size: v })} unit="px" />
				<Range id="term-line" label="Line height" min={LINE_HEIGHT.min} max={LINE_HEIGHT.max} step={LINE_HEIGHT.step} value={t.line_height_pct} show={(v) => (v / 100).toFixed(2)} onChange={(v) => edit({ line_height_pct: v })} scale={100} />
				{t.line_height_pct > 100 && <p class="hint">Above 1.00, the lines of boxes agents draw show gaps between rows.</p>}

				<ul class="toggles">
					<li>
						<ToggleRow title="Ligatures" detail={<>{font.ligatures ? "Join pairs like => and != into one sign" : `${font.label} has no ligatures; this has no effect with it`}</>} aria-label="Ligatures" checked={t.ligatures} onChange={() => edit({ ligatures: !t.ligatures })} />
					</li>
				</ul>

				{error && (
					<p class="error-text section-error" role="alert">
						Not saved to your profile: {error}
					</p>
				)}
				<div class="panel-actions">
					<p class="hint">Open terminals change at once.</p>
					<Button type="button" disabled={sameType(t, DEFAULT_TYPE)} onClick={() => set(DEFAULT_TYPE)} icon={Icon.refresh}>
						Reset
					</Button>
				</div>
			</div>
		</Fold>
	);
}

/** A slider with a number field beside it, for the same value. `scale` divides what the field shows. */
function Range({ id, label, min, max, step, value, show, onChange, unit, scale = 1 }: { id: string; label: string; min: number; max: number; step: number; value: number; show: (v: number) => string; onChange: (v: number) => void; unit?: string; scale?: number }) {
	const at = `${((value - min) / (max - min)) * 100}%`;
	const clamp = (v: number) => Math.min(max, Math.max(min, Math.round(v / step) * step));
	return (
		<div class="field appearance-range">
			<div class="appearance-range-head">
				<label for={id}>{label}</label>
				<span class="appearance-num">
					<input
						class="input"
						type="number"
						aria-label={`${label}${unit ? ` in ${unit}` : ""}`}
						min={min / scale}
						max={max / scale}
						step={step / scale}
						value={scale === 1 ? value : (value / scale).toFixed(2)}
						onChange={(e) => {
							const v = Number(e.currentTarget.value);
							if (Number.isFinite(v)) onChange(clamp(v * scale));
						}}
					/>
					{unit && <span>{unit}</span>}
				</span>
			</div>
			<div class="resize-track" style={{ "--at": at }}>
				<span class="resize-rail" aria-hidden="true" />
				<span class="resize-fill" aria-hidden="true" style={{ width: at }} />
				<input id={id} class="resize-range" type="range" min={min} max={max} step={step} value={value} aria-valuetext={show(value)} onInput={(e) => onChange(Number(e.currentTarget.value))} />
			</div>
		</div>
	);
}
