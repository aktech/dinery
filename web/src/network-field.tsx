// The Network section, one component for New agent, the schedule form,
// Sandbox settings and the default in Agent defaults: a choice of four,
// what the sandbox can then reach, and the hosts typed for that choice.

import { useEffect, useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import type { Dine, MachineState } from "./dine";
import type { Network, Request } from "./types";
import { DEV_HOSTS, OPEN, defaultNetwork, formOf, hostProblem, networkOf, reachSentence, type NetForm, type NetPreset } from "./network";
import { Segmented } from "./segmented";
import { Button, Icon } from "./ui";

const CHOICES: { value: NetPreset; label: string; icon: typeof Icon.globe; title: string }[] = [
	{ value: "open", label: "Open", icon: Icon.globe, title: "The public internet" },
	{ value: "dev", label: "Dev hosts", icon: Icon.box, title: "Only package registries, GitHub and model APIs" },
	{ value: "only", label: "Only listed", icon: Icon.list, title: "Only the hosts you list" },
	{ value: "none", label: "No network", icon: Icon.unplugged, title: "No hosts at all" },
];

/**
 * The default network machine `m` gives the signed-in person's new sandboxes
 * (their own, else the owner's, else the public internet), and whether it is
 * their own. Null until the machine has answered.
 */
export function useDefaultNetwork(dine: Dine, m: MachineState | undefined): { network: Network; own: boolean } | null {
	const [got, setGot] = useState<{ network: Network; own: boolean } | null>(null);
	useEffect(() => {
		if (!m) return;
		let live = true;
		const ask = (req: Request) => dine.request(m.machine, req).catch(() => null);
		void Promise.all([ask({ op: "me" }), ask({ op: "profile_get" })]).then(([me, p]) => {
			if (!live) return;
			// A device names no one: the owner's default. A machine from before defaults: the public internet.
			const email = me?.result === "me" ? me.email : null;
			const profile = p?.result === "profile" ? p.profile : null;
			setGot({ network: defaultNetwork(profile, email), own: !!email && !!profile?.networks?.[email] });
		});
		return () => {
			live = false;
		};
	}, [m?.machine.id]);
	return got;
}

/**
 * A form's network: the default until the person picks, then their pick.
 * `initial`: a saved choice (an edited schedule's); null follows the default.
 */
export function useNetworkChoice(dine: Dine, m: MachineState | undefined, initial: Network | null = null) {
	const def = useDefaultNetwork(dine, m);
	const [picked, setPicked] = useState<NetForm | null>(initial ? formOf(initial) : null);
	const form = picked ?? formOf(def?.network ?? OPEN);
	return {
		form,
		set: setPicked,
		/** The network the form shows. */
		network: networkOf(form),
		/** Still the default: nothing was picked. */
		isDefault: picked === null,
		/** The default has not arrived yet. */
		loading: picked === null && def === null,
	};
}

/** Edits a network already in force (a sandbox's, a saved default): the edit, or `current` before any; `changed` once it differs. A new `current` drops the edit. */
export function useNetworkDraft(current: Network) {
	const key = JSON.stringify(current);
	const [draft, setDraft] = useState<NetForm | null>(null);
	useEffect(() => setDraft(null), [key]);
	const form = draft ?? formOf(current);
	return { form, set: setDraft, network: networkOf(form), changed: draft !== null && JSON.stringify(networkOf(draft)) !== key };
}

/** The Network field with its label: the choice, what it reaches, and its hosts. `credHosts`: where the agent's credentials go, always reachable. */
export function NetworkField({ form, onChange, credHosts, note, disabled, idPrefix = "net", credWhere = "the credentials in Access" }: { form: NetForm; onChange: (f: NetForm) => void; credHosts: string[]; note?: ComponentChildren; disabled?: boolean; idPrefix?: string; credWhere?: string }) {
	const network = networkOf(form);
	// Every place it sits is already headed Network (a fold or a disclosure), so it has no label of its own.
	return (
		<div class="field net-field">
			<Segmented
				label="Network"
				value={form.preset}
				options={CHOICES.map((c) => ({ value: c.value, title: c.title, icon: <c.icon size={15} />, label: c.label }))}
				onChange={(preset) => !disabled && onChange({ ...form, preset })}
			/>
			<p class="net-reach" aria-live="polite">
				{reachSentence(network, credHosts)}
			</p>
			{note && <p class="hint">{note}</p>}
			{form.preset === "dev" && (
				<details class="net-dev">
					<summary>The {DEV_HOSTS.length} dev hosts</summary>
					<p class="mono">{DEV_HOSTS.join(", ")}</p>
				</details>
			)}
			{form.preset !== "none" && <HostList form={form} onChange={onChange} disabled={disabled} idPrefix={idPrefix} />}
			<p class="hint">{form.preset === "open" ? `The hosts of ${credWhere} are reachable too.` : `The hosts of ${credWhere} are always reachable; everything else is blocked.`}</p>
		</div>
	);
}

/** The hosts typed for the choice: chips to remove, and a box to add. Open blocks hosts or allows addresses on the home network; a list adds. */
function HostList({ form, onChange, disabled, idPrefix }: { form: NetForm; onChange: (f: NetForm) => void; disabled?: boolean; idPrefix: string }) {
	const [host, setHost] = useState("");
	const [problem, setProblem] = useState<string | null>(null);
	const open = form.preset === "open";
	const add = (list: "allow" | "deny") => {
		const h = host.trim().toLowerCase();
		if (!h || disabled) return;
		const p = hostProblem(h, form, list);
		setProblem(p);
		if (p) return;
		// A host moves between the lists rather than sit in both.
		const other = list === "allow" ? "deny" : "allow";
		onChange({ ...form, [list]: [...form[list], h], [other]: form[other].filter((x) => x !== h) });
		setHost("");
	};
	const remove = (list: "allow" | "deny", h: string) => onChange({ ...form, [list]: form[list].filter((x) => x !== h) });
	const rows = [...form.allow.map((h) => ["allow", h] as const), ...(open ? form.deny.map((h) => ["deny", h] as const) : [])];
	const errId = `${idPrefix}-host-error`;
	return (
		<>
			{rows.length > 0 && (
				<ul class="chips net-hosts" aria-label="Hosts">
					{rows.map(([list, h]) => (
						<li key={list + h} class={`chip ${list}`}>
							{list === "allow" ? <Icon.check size={14} /> : <Icon.stop size={14} />}
							<span class="mono">{open ? (list === "allow" ? "Allowed " : "Blocked ") : ""}{h}</span>
							<button type="button" aria-label={`Remove ${h}`} disabled={disabled} onClick={() => remove(list, h)}>
								<Icon.close size={16} />
							</button>
						</li>
					))}
				</ul>
			)}
			<div class="inline-form host-form">
				<input
					class="input mono"
					aria-label={open ? "Host to block, or address to allow" : "Host to add"}
					aria-invalid={problem ? true : undefined}
					aria-describedby={problem ? errId : undefined}
					placeholder={open ? "ads.example.com or 10.0.0.20" : "example.com, *.example.org or 10.0.0.0/24"}
					value={host}
					disabled={disabled}
					onInput={(e) => {
						setHost(e.currentTarget.value);
						setProblem(null);
					}}
					// Enter adds the host; it never submits the form around it.
					onKeyDown={(e) => {
						if (e.key !== "Enter" || e.metaKey || e.ctrlKey) return;
						e.preventDefault();
						add(open ? "deny" : "allow");
					}}
					autoCapitalize="off"
					autoCorrect="off"
					spellcheck={false}
					enterKeyHint="done"
				/>
				{open ? (
					<>
						<Button class="btn-quiet" type="button" disabled={disabled || !host.trim()} onClick={() => add("deny")} icon={Icon.stop}>
							Block
						</Button>
						<Button class="btn-quiet" type="button" disabled={disabled || !host.trim()} onClick={() => add("allow")} icon={Icon.check}>
							Allow
						</Button>
					</>
				) : (
					<Button class="btn-quiet" type="button" disabled={disabled || !host.trim()} onClick={() => add("allow")} icon={Icon.plus}>
						Add
					</Button>
				)}
			</div>
			{problem && (
				<p class="error-text" id={errId} role="alert">
					{problem}
				</p>
			)}
			{open && <p class="hint">Allow a machine on your home network by its address, like 10.0.0.20 or 10.0.0.0/24. A name that points there works once its address is allowed.</p>}
		</>
	);
}
