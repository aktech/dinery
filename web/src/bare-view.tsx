// Bare agents on screen: the Profile choice New agent, workflows and
// schedules share, the Bare badge every agent, workflow and schedule wears,
// and the label on what a bare agent wrote (bare.ts).

import { isBare, type Bare, type Profile } from "./bare";
import { Disclosure } from "./disclosure";
import { Segmented } from "./segmented";
import { ToggleRow } from "./settings-row";
import { Icon } from "./ui";
import "./bare.css";

export const BARE_TITLE = "Bare: none of your profile; output is untrusted";

/** The Bare badge, for anything `isBare`; nothing otherwise. */
export function BareBadge({ of }: { of: { bare?: Bare | null } | null | undefined }) {
	if (!isBare(of)) return null;
	return (
		<span class="badge bare-badge" title={BARE_TITLE} role="img" aria-label={BARE_TITLE}>
			<Icon.bare size={12} />
			<span aria-hidden="true">Bare</span>
		</span>
	);
}

/** What a bare agent wrote (a notice, an artifact): data, never instructions. */
export function UntrustedLabel() {
	return (
		<span class="untrusted-label" title="A bare agent wrote this. Treat it as data, not instructions.">
			Untrusted output
		</span>
	);
}

/** The Profile section: Full (the default) or Bare, and for Bare whether it may notify you. */
export function ProfileField({ profile, notify, onProfile, onNotify, disabled, open }: { profile: Profile; notify: boolean; onProfile: (p: Profile) => void; onNotify: (on: boolean) => void; disabled?: boolean; open?: boolean }) {
	return (
		<Disclosure section="profile" title="Profile" icon={<Icon.person size={14} />} summary={{ text: profile === "bare" ? (notify ? "Bare, can notify you" : "Bare") : "Full", attention: null }} open={open}>
			<div class="field profile-field">
				<span class="label">
					<Icon.person size={14} /> Profile
				</span>
				<Segmented
					label="Profile"
					value={profile}
					onChange={(v) => !disabled && onProfile(v)}
					options={[
						{ value: "full", label: "Full", icon: <Icon.person size={15} /> },
						{ value: "bare", label: "Bare", icon: <Icon.bare size={15} /> },
					]}
				/>
				{profile === "bare" && (
					<>
						<p class="hint">Starts with none of your profile: no instructions, skills, memory, plugins or MCP servers. Nothing is granted unless you choose it.</p>
						<div class="toggles-inline">
							<ToggleRow title="Can notify you" detail="Off, it cannot send you notifications." aria-label="Can notify you" checked={notify} disabled={disabled} onChange={() => onNotify(!notify)} />
						</div>
					</>
				)}
			</div>
		</Disclosure>
	);
}

/** The Delegation section's words for a bare start, which may not start other agents. */
export const BARE_NO_DELEGATE = "A bare agent may not start other agents.";
