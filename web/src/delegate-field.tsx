import { ToggleRow } from "./settings-row";

/** One line for a folded form section: what the setting is now. */
export function delegateLabel(level: number): string {
	return level <= 0 ? "Agents cannot start agents" : level === 1 ? "Agents can start agents" : "Agents can start agents that start agents";
}

/** "Allow agents to start other agents": off unless the person turns it on. With it off, dined opens no way into the fleet from the sandbox. */
export function DelegateField({ level, onChange, most = 2, disabled = false }: { level: number; onChange: (level: number) => void; most?: number; disabled?: boolean }) {
	const on = level > 0;
	return (
		<div class="toggles-inline">
			<ToggleRow title="Allow agents to start other agents" detail={<>{on ? "Its agents can run dine new to start agents in new sandboxes on the fleet, at most 4 at once, with the machine's default credentials." : "Off: its agents cannot reach dine at all."}</>} aria-label="Allow agents to start other agents" checked={on} disabled={disabled || most < 1} onChange={() => onChange(on ? 0 : 1)} />
			{on && most >= 2 && (
				<ToggleRow title="Let those agents start their own" detail="Off, the agents it starts cannot start more. Never deeper than two levels." aria-label="Let those agents start their own" checked={level >= 2} disabled={disabled} onChange={() => onChange(level >= 2 ? 1 : 2)} />
			)}
		</div>
	);
}
