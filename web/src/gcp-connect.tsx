// Settings > Connectors > Google Cloud: Connect Google Cloud with one
// consent and no key. The person types the project and picks what agents may
// do; every role and everything made is listed before Google opens. The
// machine uses Google's one-time token to make a workload identity pool that
// trusts only its own key, revokes the token, and from then on reaches the
// project with no secret at Google at all.

import { useEffect, useState } from "preact/hooks";
import { useAct } from "./use-act";
import type { Dine } from "./dine";
import { ConfirmButton } from "./confirm";
import { ButtonGroup, SettingsCard, SettingsRow, SettingsRows, Status, ToggleRow } from "./settings-row";
import { ServiceLogo } from "./logos/logo";
import { inPlainWords } from "./machine-error";
import type { ConnectorClient, CredInfo, MachineInfo } from "./types";
import { Button, Command, Icon, toast } from "./ui";
import { callbackUri, rememberFlow } from "./connectors-view";
import { useCredEdit } from "./cred-edit";
import { allTags } from "./cred-tags";
import { TagBadges } from "./tag-badges";
import { accountLine, beginWhy, type Choice, forgetGcpFlow, gcpFlowFor, PRESETS, planLines, rememberGcpFlow, rolesFor, stays } from "./gcp-view";

const redirect = () => callbackUri(location.origin);
const store = () => (typeof sessionStorage === "undefined" ? null : sessionStorage);

/** /connectors/callback answered `cloud_connecting`: this card follows it from Connectors. */
export const followGcp = (machine: string, id: string) => {
	const s = store();
	if (s) rememberGcpFlow(s, machine, id);
};

/** What agents may do in which project, with everything that will be made said before Google opens. */
export function PlanPanel({ dine, machine, clients, owner, onStarted, onCancel }: { dine: Dine; machine: MachineInfo; clients: ConnectorClient[]; owner: boolean; onStarted: (id: string) => void; onCancel: () => void }) {
	const [busy, act] = useAct(machine);
	const [project, setProject] = useState("");
	const [choice, setChoice] = useState<Choice>("read-only");
	const [custom, setCustom] = useState("");
	const [tags, setTags] = useState("");
	const [client, setClient] = useState(clients[0]?.id ?? "");
	const roles = rolesFor(choice, custom);
	const actAs = PRESETS.find((p) => p.id === choice)?.actAs ?? false;
	const c = clients.find((x) => x.id === client);
	const why = !owner ? "Only the owner connects cloud accounts" : !c ? "Add a Google OAuth client first, under Google below" : c.redirect_uri !== redirect() ? `The Google client sends people back to ${c.redirect_uri}, not this app's address` : beginWhy(project, roles);
	const begin = () =>
		act(async () => {
			const r = await dine.request(machine, {
				op: "gcp_connect_begin",
				project_id: project.trim(),
				...(choice === "custom" ? { roles } : { preset: choice }),
				client,
				redirect_uri: redirect(),
				tags: tags.split(",").map((t) => t.trim()).filter(Boolean),
			});
			if (r.result === "error") throw new Error(r.message);
			if (r.result !== "gcp_connect_start") throw new Error("unexpected reply");
			const s = store();
			if (s) {
				rememberFlow(s, r.url, machine.id);
				rememberGcpFlow(s, machine.id, r.id);
			}
			onStarted(r.id);
			location.assign(r.url);
		});
	return (
		<div class="panel conn-picker">
			<h3 class="panel-title">
				<ServiceLogo kind="gcp" size={16} />
				What may agents do?
			</h3>
			<div class="field">
				<label for="gcp-project">Project id</label>
				<input id="gcp-project" class="input mono" autoCapitalize="off" autoComplete="off" spellcheck={false} value={project} onInput={(e) => setProject(e.currentTarget.value)} placeholder="demo-project" />
			</div>
			<ul class="toggles" aria-label="The roles agents get">
				{PRESETS.map((p, i) => (
					<li key={p.id}>
						<ToggleRow title={i === 0 ? <>{p.label} <span class="badge cred-ro">Recommended</span></> : p.label} detail={p.detail} type="radio" name="gcp-access" aria-label={p.label} checked={choice === p.id} onChange={() => setChoice(p.id)} />
					</li>
				))}
				<li>
					<ToggleRow title="My own roles" detail="Predefined or custom roles, one per line. Roles that can mint credentials or change IAM (Owner, Editor, Service Account Token Creator) are refused." type="radio" name="gcp-access" aria-label="My own roles" checked={choice === "custom"} onChange={() => setChoice("custom")} />
				</li>
			</ul>
			{choice === "custom" && (
				<div class="field">
					<label for="gcp-roles">Roles</label>
					<textarea id="gcp-roles" class="input mono" rows={3} spellcheck={false} value={custom} onInput={(e) => setCustom(e.currentTarget.value)} placeholder="roles/logging.viewer" />
				</div>
			)}
			<div class="field">
				<label for="gcp-tags">Tags (optional, comma separated)</label>
				<input id="gcp-tags" class="input" autoComplete="off" value={tags} onInput={(e) => setTags(e.currentTarget.value)} placeholder="work" />
			</div>
			{clients.length > 1 && (
				<div class="field">
					<label for="gcp-client">Sign in through</label>
					<select id="gcp-client" class="input" value={client} onChange={(e) => setClient(e.currentTarget.value)}>
						{clients.map((x) => (
							<option key={x.id} value={x.id}>
								{x.label || "Default"} Google client
							</option>
						))}
					</select>
				</div>
			)}
			{!c && <p class="row-note">Connect Google Cloud signs in once through your Google OAuth client: add one first, under Google below.</p>}
			<p class="hint">dine will make, then connect:</p>
			<ul class="gcp-plan">
				{planLines(project.trim(), roles, actAs).map((l) => (
					<li key={l} class="hint">
						{l}
					</li>
				))}
			</ul>
			<p class="hint">Making these needs Owner on the project, or IAM, Service Account and Workload Identity Pool admin there.</p>
			<div class="panel-actions">
				<Button class="btn-primary" icon={Icon.open} busy={busy} why={why} onClick={() => void begin()}>
					Continue to Google
				</Button>
				<Button class="btn-quiet" onClick={onCancel}>
					Cancel
				</Button>
			</div>
		</div>
	);
}

/** How a connection is going: each step made so far; on failure, why and what stays in the project. */
export function Progress({ state, message, steps, cleanup, onClose }: { state: string; message?: string; steps: string[]; cleanup: string[]; onClose: () => void }) {
	const failed = state === "failed";
	return (
		<div class="panel conn-picker" role="status">
			<h3 class="panel-title">
				<ServiceLogo kind="gcp" size={16} />
				{failed ? "Google Cloud did not connect" : state === "consent" ? "Waiting for Google's consent" : "Setting up the project"}
			</h3>
			{steps.length > 0 && (
				<ul class="gcp-steps">
					{steps.map((s) => (
						<li key={s} class="hint">
							<Icon.check size={12} /> {s}
						</li>
					))}
				</ul>
			)}
			{failed ? (
				<>
					<p class="row-note cred-note is-invalid">
						<Icon.alert size={14} />
						{message ?? "Google refused."}
					</p>
					{cleanup.length > 0 && (
						<>
							<p class="hint">What was made stays in the project; to remove it:</p>
							{cleanup.map((x) => (
								<Command key={x} text={x} />
							))}
						</>
					)}
				</>
			) : (
				<p class="hint">{state === "consent" ? "Agree on Google's page; this card goes on by itself." : "Google can take a few minutes to apply new roles; this card turns to Connected by itself."}</p>
			)}
			<div class="panel-actions">
				<Button class="btn-quiet" onClick={onClose}>
					{failed ? "Close" : "Hide"}
				</Button>
			</div>
		</div>
	);
}

export function GcpAccountRow({ dine, machine, c, reload }: { dine: Dine; machine: MachineInfo; c: CredInfo; reload: () => Promise<void> }) {
	const e = useCredEdit(c, c.cloud?.provider === "gcp" ? c.cloud.project_id : c.name);
	const [busy, act] = useAct(machine);
	const [gone, setGone] = useState(false);
	const left = c.cloud ? stays(c.cloud) : { text: "", commands: [] };
	return (
		<SettingsRow
			mark={<ServiceLogo kind="gcp" size={18} />}
			title={e.title}
			badges={e.tags}
			pencil={e.pencil}
			editor={e.editor}
			actions={
				<ConfirmButton
					icon={Icon.trash}
					label="Disconnect"
					confirm="Delete dine's key"
					title="Deletes dine's key, so dine can no longer reach the project; what dine made stays there"
					onConfirm={() =>
						void act(async () => {
							const r = await dine.request(machine, { op: "cred_remove", name: c.id ?? c.name });
							if (r.result === "error") throw new Error(r.message);
							setGone(true);
							toast(`Disconnected ${c.name}; its pool and service account stay in the project`);
							await reload();
						})
					}
				>
					Disconnect
				</ConfirmButton>
			}
			details={
				<div class="gcp-stays">
					<p class="hint">{left.text}</p>
					{left.commands.map((x) => (
						<Command key={x} text={x} />
					))}
				</div>
			}
		>
			<span class="row-sub">{[e.sub, c.cloud ? accountLine(c.cloud) : "", c.cloud?.provider === "gcp" ? c.cloud.client_email : ""].filter(Boolean).join(" · ")}</span>
			{(busy || gone) && <span class="row-sub">{gone ? "Disconnected" : "Working…"}</span>}
		</SettingsRow>
	);
}

/** The Google Cloud card: the keyless accounts, and Connect Google Cloud. */
export function GcpSection({ dine, machine, owner, clients, accounts: list, reload }: { dine: Dine; machine: MachineInfo; owner: boolean; clients: ConnectorClient[]; accounts: CredInfo[]; reload: () => Promise<void> }) {
	const [picking, setPicking] = useState(false);
	const [flowId, setFlowId] = useState<string | null>(() => store() && gcpFlowFor(store()!, machine.id));
	const [flow, setFlow] = useState<{ state: string; message?: string; steps: string[]; cleanup: string[] } | null>(null);
	const close = () => {
		const s = store();
		if (s) forgetGcpFlow(s, machine.id);
		setFlowId(null);
		setFlow(null);
	};
	useEffect(() => {
		if (!flowId) return;
		let gone = false;
		const tick = async () => {
			const r = await dine.request(machine, { op: "gcp_connect_status", id: flowId }).catch(() => null);
			if (gone || !r) return;
			if (r.result === "error") return close();
			if (r.result !== "cloud_connect_state") return;
			if (r.state === "connected") {
				toast(`Connected Google Cloud ${r.credential?.name ?? ""}`.trim());
				close();
				await reload();
				return;
			}
			setFlow({ state: r.state, message: r.message, steps: r.steps ?? [], cleanup: r.cleanup ?? [] });
		};
		void tick();
		const t = setInterval(() => void tick(), 2000);
		return () => {
			gone = true;
			clearInterval(t);
		};
	}, [flowId, flow?.state === "failed"]);
	const working = flow && flow.state !== "failed";
	return (
		<SettingsCard
			mark={<ServiceLogo kind="gcp" size={18} />}
			title="Google Cloud"
			badges={<TagBadges tags={allTags(list)} />}
			summary={list.length ? (list.length === 1 ? "1 project" : `${list.length} projects`) : "One consent; no key at Google, the roles you pick only"}
			status={working ? <Status tone="needs">Setting up</Status> : list.length ? <Status tone="ok">Connected</Status> : <Status tone="off">Not connected</Status>}
			remember={{ page: "connectors", group: "gcp" }}
		>
			{list.length > 0 && (
				<SettingsRows tree label="Google Cloud projects">
					{list.map((c) => (
						<GcpAccountRow key={c.id ?? c.name} dine={dine} machine={machine} c={c} reload={reload} />
					))}
				</SettingsRows>
			)}
			<div class="scard-pad">
				{flow ? (
					<Progress {...flow} onClose={close} />
				) : picking ? (
					<PlanPanel dine={dine} machine={machine} clients={clients} owner={owner} onStarted={setFlowId} onCancel={() => setPicking(false)} />
				) : (
					<>
						{!list.length && <p class="hint">One consent: dine makes a workload identity pool in your project that trusts only dine's own key, with the roles you pick, and forgets Google's token. No key is made or pasted, and sandboxes only see placeholders.</p>}
						<ButtonGroup>
							<Button class={list.length ? "btn-quiet" : "btn-primary"} icon={list.length ? Icon.plus : Icon.plug} why={owner ? undefined : "Only the owner connects cloud accounts"} onClick={() => setPicking(true)}>
								{list.length ? "Connect another project" : "Connect Google Cloud"}
							</Button>
						</ButtonGroup>
					</>
				)}
			</div>
		</SettingsCard>
	);
}
