// The live checklist while a sandbox boots, from the detail dined reports.

import { bootSteps, failureSentence, type Install } from "./boot";
import { Icon } from "./ui";

/** The live checklist while a sandbox is created or restarted, or what went wrong. The buttons below a failure say what to do about it.
 * `paused`: dine paused the sandbox; what the list says of it ("Paused, idle for 2h", "Resuming"). */
export function BootSteps({ detail, state, install, paused }: { detail: string | null; state: string; install?: Install; paused?: string }) {
	if (paused && (state === "stopped" || state === "restarting"))
		return (
			<div class={`boot-state ${state}`} role="status">
				<span class="boot-state-icon">{paused === "Resuming" ? <span class="spinner" aria-hidden="true" /> : <Icon.pause size={20} />}</span>
				<div>
					<strong>{paused}</strong>
					<p>{paused === "Resuming" ? "dine is bringing this paused sandbox back, with its agents where they were." : "dine paused this sandbox to give its memory back. Opening it brings it back, with its agents where they were."}</p>
				</div>
			</div>
		);
	if (state === "failed")
		return (
			<div class="boot-state failed" role="alert">
				<span class="boot-state-icon">
					<Icon.alert size={20} />
				</span>
				<div>
					<strong>The sandbox failed</strong>
					<p>{failureSentence(detail)}</p>
				</div>
			</div>
		);
	if (state === "stopped")
		return (
			<div class="boot-state stopped">
				<span class="boot-state-icon">
					<Icon.unplugged size={20} />
				</span>
				<div>
					<strong>This sandbox is stopped</strong>
					<p>Starting it resumes its agents where they were.</p>
				</div>
			</div>
		);
	if (state === "restarting")
		return (
			<div class="boot-state restarting">
				<span class="boot-state-icon">
					<span class="spinner" aria-hidden="true" />
				</span>
				<div>
					<strong>Restarting</strong>
					<p>{detail ? detail.charAt(0).toUpperCase() + detail.slice(1) + "." : "Applying the change."} The agents pick up where they were.</p>
				</div>
			</div>
		);
	return (
		<ol class="boot" aria-label="Starting">
			{bootSteps(detail, state, install).map((s) => (
				<li key={s.key} class={s.phase}>
					<span class="tick" key={s.phase === "done" ? "done" : "open"}>
						{s.phase === "done" && <Icon.check size={14} />}
					</span>
					<span>{s.label}</span>
				</li>
			))}
		</ol>
	);
}
