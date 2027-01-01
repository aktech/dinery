// Settings > Connectors > Azure: Connect Azure in one sign-in. The owner's
// Entra app is set once, with dine's certificate (no client secret); then
// each account is one Microsoft sign-in, a scope and a role picked from what
// the sign-in may see, shown in full before anything is given. The machine
// keeps the person's token in memory only, gives the role, and forgets it.

import { useEffect, useState } from "preact/hooks";
import { useAct } from "./use-act";
import type { Dine } from "./dine";
import { ConfirmButton } from "./confirm";
import { ButtonGroup, SettingsCard, SettingsRow, SettingsRows, Status, ToggleRow } from "./settings-row";
import { ServiceLogo } from "./logos/logo";
import { inPlainWords } from "./machine-error";
import type { AzureAppInfo, AzureRole, AzureSetupStart, AzureSubscription, CredInfo, MachineInfo } from "./types";
import { Button, Command, Icon, toast } from "./ui";
import { copyText, domFallback } from "./copy";
import { openTab } from "./new-tab";
import { callbackUri, rememberFlow } from "./connectors-view";
import { useCredEdit } from "./cred-edit";
import { allTags } from "./cred-tags";
import { TagBadges } from "./tag-badges";
import { goTo } from "./link";
import { SETUP_PERMISSIONS, accountLine, azureFlowFor, certCommand, chooseWhy, forgetAzureFlow, grantLine, rememberAzureFlow, scopeOf, stays } from "./azure-view";

const redirect = () => callbackUri(location.origin);
const store = () => (typeof sessionStorage === "undefined" ? null : sessionStorage);

/** What the machine said of a Connect Azure that is waiting for a choice. */
export interface Choosing {
	id: string;
	tenant?: string;
	account?: string;
	subscriptions: AzureSubscription[];
	roles: AzureRole[];
}

/** Sends the browser to Microsoft's sign-in for a new account, or to remove `remove`. */
async function signIn(dine: Dine, machine: MachineInfo, req: { app?: string; tenant?: string; remove?: string }) {
	const r = await dine.request(machine, { op: "azure_connect_begin", ...req, redirect_uri: redirect() });
	if (r.result === "error") throw new Error(r.message);
	if (r.result !== "azure_connect_start") throw new Error("unexpected reply");
	const s = store();
	if (s) {
		rememberFlow(s, r.url, machine.id);
		rememberAzureFlow(s, machine.id, r.id);
	}
	location.assign(r.url);
}

/** The owner's Entra app: set it once, then add dine's certificate to it. */
export function AppSetup({ dine, machine, apps, owner, onSet }: { dine: Dine; machine: MachineInfo; apps: AzureAppInfo[]; owner: boolean; onSet: (a: AzureAppInfo[]) => void }) {
	const [busy, act] = useAct(machine);
	const [clientId, setClientId] = useState("");
	const [permission, setPermission] = useState<"create" | "all">("create");
	const [tenant, setTenant] = useState("");
	const [start, setStart] = useState<AzureSetupStart | null>(null);
	const app = apps[0];
	const setUp = () =>
		act(async () => {
			const r = await dine.request(machine, { op: "azure_setup_begin", permission, redirect_uri: redirect(), ...(tenant.trim() ? { tenant: tenant.trim() } : {}) });
			if (r.result === "error") throw new Error(r.message);
			if (r.result === "azure_setup_start") setStart(r);
		});
	// Until the sign-in is done: asked every few seconds.
	useEffect(() => {
		if (!start) return;
		let gone = false;
		const t = setInterval(async () => {
			const r = await dine.request(machine, { op: "azure_setup_status", id: start.id }).catch(() => null);
			if (gone || !r) return;
			if (r.result === "error") return (setStart(null), toast(inPlainWords(r.message, machine.name), "bad"));
			if (r.result !== "azure_setup_state" || r.state === "waiting") return;
			setStart(null);
			if (r.state !== "done") return toast(r.message ?? "Azure was not set up", "bad");
			toast(`Set up Azure: made the app ${r.app?.label ?? ""} in directory ${r.tenant ?? "?"}${r.account ? `, signed in as ${r.account}` : ""}`);
			const l = await dine.request(machine, { op: "azure_app_list" });
			if (l.result === "azure_apps") onSet(l.apps);
		}, 3000);
		return () => {
			gone = true;
			clearInterval(t);
		};
	}, [start?.id]);
	const mismatch = app && app.redirect_uri !== redirect();
	const guid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(clientId.trim());
	const set = (client_id: string) =>
		act(async () => {
			const r = await dine.request(machine, { op: "azure_app_set", client_id, redirect_uri: redirect() });
			if (r.result === "error") throw new Error(r.message);
			if (r.result === "azure_apps") onSet(r.apps);
		});
	if (!app) {
		if (start)
			return (
				<SetupCode
					start={start}
					onCancel={() =>
						void act(async () => {
							await dine.request(machine, { op: "azure_setup_cancel", id: start.id });
							setStart(null);
						})
					}
				/>
			);
		return (
			<div class="panel conn-picker">
				<h3 class="panel-title">
					<ServiceLogo kind="azure" size={16} />
					Set up Azure, once
				</h3>
				<p class="hint">Connect Azure goes through one multi-tenant Entra app of yours, with no client secret: its only credential is a certificate whose key never leaves this machine. dine makes the app for you in one Microsoft sign-in, asking for one permission:</p>
				<ul class="toggles" aria-label="The Graph permission">
					{SETUP_PERMISSIONS.map((x, i) => (
						<li key={x.key}>
							<ToggleRow title={i === 0 ? <>{x.name} <span class="badge cred-ro">Least</span></> : x.name} detail={x.detail} type="radio" name="az-setup-perm" aria-label={x.name} checked={permission === x.key} onChange={() => setPermission(x.key)} />
						</li>
					))}
				</ul>
				<p class="hint">You sign in at Microsoft's own page with a code, through Microsoft's Graph Command Line Tools. dine uses only this permission, once, to make the app with this address as its redirect and its certificate, then forgets the sign-in; no refresh token is kept. The sign-in can also carry Graph permissions your directory gave Microsoft Graph Command Line Tools before; dine uses none of them. Whoever enters the code owns the app: enter it yourself.</p>
				<details class="conn-advanced">
					<summary>Advanced</summary>
					<div class="field">
						<label for="az-setup-tenant">Directory (optional)</label>
						<input id="az-setup-tenant" class="input mono" autoCapitalize="off" autoComplete="off" spellcheck={false} value={tenant} onInput={(e) => setTenant(e.currentTarget.value)} placeholder="example.onmicrosoft.com" />
					</div>
					<p class="hint">Or make the app with the Azure CLI, signed in to your own directory:</p>
					<Command text={`scripts/azure-app.sh ${redirect()}`} />
					<p class="hint">Or register it yourself (multi-tenant, web redirect {redirect()}) and give its Application (client) ID:</p>
					<div class="field">
						<label for="az-client">Application (client) ID</label>
						<input id="az-client" class="input mono" autoCapitalize="off" autoComplete="off" spellcheck={false} value={clientId} onInput={(e) => setClientId(e.currentTarget.value)} placeholder="00000000-0000-0000-0000-000000000000" />
					</div>
					<Button class="btn-quiet" icon={Icon.plus} busy={busy} why={!owner ? "Only the owner sets the fleet's app" : guid ? undefined : "Paste the app's client id"} onClick={() => void set(clientId.trim())}>
						Use this app
					</Button>
				</details>
				<div class="panel-actions">
					<Button class="btn-primary" icon={Icon.plug} busy={busy} why={owner ? undefined : "Only the owner sets up Azure"} onClick={() => void setUp()}>
						Set up Azure (once)
					</Button>
				</div>
			</div>
		);
	}
	return (
		<details class="conn-advanced">
			<summary>
				Entra app {app.label} · certificate {app.thumbprint.slice(0, 8)}… · ends {new Date(app.expires * 1000).getFullYear()}
			</summary>
			<p class="hint">Application {app.client_id}. If the app does not have dine's certificate yet, save it as dine-azure.pem and add it:</p>
			<Command text={certCommand(app.client_id)} />
			<ButtonGroup>
				<Button
					class="btn-quiet"
					icon={Icon.copy}
					onClick={() =>
						void copyText(app.cert_pem, { clipboard: navigator.clipboard, fallback: domFallback }).then((ok) => toast(ok ? "Copied dine's certificate (public)" : "Could not copy", ok ? undefined : "bad"))
					}
				>
					Copy the certificate
				</Button>
				{mismatch && (
					<Button class="btn-quiet" icon={Icon.refresh} busy={busy} why={owner ? undefined : "Only the owner sets the fleet's app"} onClick={() => void set(app.client_id)}>
						Use this address
					</Button>
				)}
			</ButtonGroup>
			{mismatch && <p class="row-note">The app sends people back to {app.redirect_uri}; add {redirect()} to its redirect URIs in Entra, then Use this address.</p>}
		</details>
	);
}

/** Set up Azure waiting for the sign-in: the code, and one button that copies it and opens Microsoft's page. */
export function SetupCode({ start, onCancel }: { start: AzureSetupStart; onCancel: () => void }) {
	const open = () => {
		// Opened inside the click, so no popup blocker stops it.
		const opened = openTab(start.verification_uri);
		void copyText(start.user_code, { clipboard: navigator.clipboard, fallback: domFallback }).then((ok) => toast(ok ? "Copied the code: paste it at Microsoft" : "Type the code at Microsoft", ok ? undefined : "bad"));
		if (!opened) location.assign(start.verification_uri);
	};
	const permission = start.scope.replace("https://graph.microsoft.com/", "");
	return (
		<div class="panel conn-picker" role="status">
			<h3 class="panel-title">
				<ServiceLogo kind="azure" size={16} />
				Sign in to Microsoft
			</h3>
			<p class="hint">Enter this code at Microsoft yourself (whoever enters it owns dine's app), sign in to the directory that will own the app, and accept {permission}:</p>
			<p class="az-code mono" aria-label="The code to enter">
				{start.user_code}
			</p>
			<div class="panel-actions">
				<Button class="btn-primary" icon={Icon.open} onClick={open}>
					Copy the code and open Microsoft
				</Button>
				<Button class="btn-quiet" onClick={onCancel}>
					Cancel
				</Button>
			</div>
			<p class="hint">This card turns to set up by itself once you accept. The code works for 15 minutes.</p>
		</div>
	);
}

/** The choice after signing in: a subscription or resource group, and a role, with everything given said in full. */
export function ChoosePanel({ dine, machine, app, c, onDone, onCancel }: { dine: Dine; machine: MachineInfo; app: AzureAppInfo; c: Choosing; onDone: (r: { state: string; message?: string; credential?: CredInfo }) => void; onCancel: () => void }) {
	const [busy, act] = useAct(machine);
	const [sub, setSub] = useState(c.subscriptions.length === 1 ? c.subscriptions[0].id : "");
	const [group, setGroup] = useState<string | null>(null);
	const [role, setRole] = useState(c.roles[0]?.key ?? "");
	const [custom, setCustom] = useState("");
	const [label, setLabel] = useState("");
	const [tags, setTags] = useState("");
	const s = c.subscriptions.find((x) => x.id === sub);
	const scope = sub ? scopeOf(sub, group) : "";
	const preset = c.roles.find((r) => r.key === role);
	const roleName = role === "custom" ? custom.trim() : (preset?.name ?? "");
	const resources = preset?.resources ?? ["arm"];
	const why = chooseWhy(sub, role, custom);
	const give = () =>
		act(async () => {
			const r = await dine.request(machine, {
				op: "azure_connect_finish",
				id: c.id,
				scope,
				role: role === "custom" ? custom.trim() : role,
				resources,
				...(label.trim() ? { label: label.trim() } : {}),
				tags: tags.split(",").map((t) => t.trim()).filter(Boolean),
			});
			if (r.result === "error") throw new Error(r.message);
			if (r.result === "azure_connect_state") onDone(r);
		});
	return (
		<div class="panel conn-picker">
			<h3 class="panel-title">
				<ServiceLogo kind="azure" size={16} />
				What may agents do?
			</h3>
			<p class="hint">Signed in{c.account ? ` as ${c.account}` : ""} to directory {c.tenant}. Nothing is given until you choose.</p>
			<div class="field">
				<label for="az-sub">Subscription</label>
				<select id="az-sub" class="input" value={sub} onChange={(e) => (setSub(e.currentTarget.value), setGroup(null))}>
					{c.subscriptions.length > 1 && <option value="">Pick one</option>}
					{c.subscriptions.map((x) => (
						<option key={x.id} value={x.id}>
							{x.name} ({x.id})
						</option>
					))}
				</select>
			</div>
			{s && (
				<div class="field">
					<label for="az-group">Where</label>
					<select id="az-group" class="input" value={group ?? ""} onChange={(e) => setGroup(e.currentTarget.value || null)}>
						<option value="">The whole subscription</option>
						{s.groups.map((g) => (
							<option key={g} value={g}>
								Resource group {g}
							</option>
						))}
					</select>
					<p class="hint">One resource group is the least access: agents reach nothing outside it.</p>
				</div>
			)}
			<ul class="toggles" aria-label="The role">
				{c.roles.map((r, i) => (
					<li key={r.key}>
						<ToggleRow title={i === 0 ? <>{r.name} <span class="badge cred-ro">Recommended</span></> : r.name} detail={r.detail} type="radio" name="az-role" aria-label={r.name} checked={role === r.key} onChange={() => setRole(r.key)} />
					</li>
				))}
				<li>
					<ToggleRow title="Another role" detail="A built-in or custom role, by its name or id. Roles that can give roles (Owner, User Access Administrator) are refused." type="radio" name="az-role" aria-label="Another role" checked={role === "custom"} onChange={() => setRole("custom")} />
				</li>
			</ul>
			{role === "custom" && (
				<div class="field">
					<label for="az-custom">Role</label>
					<input id="az-custom" class="input mono" autoComplete="off" spellcheck={false} value={custom} onInput={(e) => setCustom(e.currentTarget.value)} placeholder="Website Contributor" />
				</div>
			)}
			<div class="field">
				<label for="az-label">Name (optional)</label>
				<input id="az-label" class="input" autoComplete="off" value={label} onInput={(e) => setLabel(e.currentTarget.value)} placeholder="Work" />
			</div>
			<div class="field">
				<label for="az-tags">Tags (optional, comma separated)</label>
				<input id="az-tags" class="input" autoComplete="off" value={tags} onInput={(e) => setTags(e.currentTarget.value)} placeholder="work" />
			</div>
			{!why && <p class="hint az-grant">{grantLine(app, roleName, scope, c.subscriptions, resources)}</p>}
			<div class="panel-actions">
				<Button class="btn-primary" icon={Icon.check} busy={busy} why={why} onClick={() => void give()}>
					Give the role and connect
				</Button>
				<Button class="btn-quiet" onClick={onCancel}>
					Cancel
				</Button>
			</div>
		</div>
	);
}

export function AzureAccountRow({ dine, machine, c, reload }: { dine: Dine; machine: MachineInfo; c: CredInfo; reload: () => Promise<void> }) {
	const e = useCredEdit(c, c.name);
	const [busy, act] = useAct(machine);
	const left = c.cloud ? stays(c.cloud) : { text: "", commands: [] };
	const [forgotten, setForgotten] = useState(false);
	return (
		<SettingsRow
			mark={<ServiceLogo kind="azure" size={18} />}
			title={e.title}
			badges={e.tags}
			pencil={e.pencil}
			editor={e.editor}
			actions={
				<ButtonGroup>
					<ConfirmButton icon={Icon.trash} label="Disconnect" confirm="Sign in to remove" title="Signs in to Microsoft to delete the role dine gave, then removes the account here" onConfirm={() => void act(() => signIn(dine, machine, { remove: c.name }))}>
						Disconnect
					</ConfirmButton>
					<ConfirmButton
						class="btn-quiet"
						icon={Icon.close}
						label="Forget here only"
						confirm="Forget; the role stays"
						title="Removes the account here without signing in; the role stays in Azure"
						onConfirm={() =>
							void act(async () => {
								const r = await dine.request(machine, { op: "cred_remove", name: c.name });
								if (r.result === "error") throw new Error(r.message);
								setForgotten(true);
								toast(`Forgot ${c.name}; its role stays in Azure`);
								await reload();
							})
						}
					>
						Forget here only
					</ConfirmButton>
				</ButtonGroup>
			}
			details={
				<div class="az-stays">
					<p class="hint">{left.text}</p>
					{left.commands.map((x) => (
						<Command key={x} text={x} />
					))}
				</div>
			}
		>
			<span class="row-sub">{[e.sub, c.cloud ? accountLine(c.cloud) : "", c.name].filter(Boolean).join(" · ")}</span>
			{(busy || forgotten) && <span class="row-sub">{forgotten ? "Forgotten" : "Working…"}</span>}
		</SettingsRow>
	);
}

/** The Azure card: the owner's app, the accounts Connect Azure made, and Connect Azure. */
export function AzureSection({ dine, machine, owner, accounts: list, reload }: { dine: Dine; machine: MachineInfo; owner: boolean; accounts: CredInfo[]; reload: () => Promise<void> }) {
	const [apps, setApps] = useState<AzureAppInfo[] | null>(null);
	const [unsupported, setUnsupported] = useState(false);
	const [busy, act] = useAct(machine);
	const [picking, setPicking] = useState(false);
	const [tenant, setTenant] = useState("");
	const [flowId, setFlowId] = useState<string | null>(() => store() && azureFlowFor(store()!, machine.id));
	const [choosing, setChoosing] = useState<Choosing | null>(null);
	const [failed, setFailed] = useState<string | null>(null);
	useEffect(() => {
		void dine.request(machine, { op: "azure_app_list" }).then(
			(r) => {
				if (r.result === "azure_apps") setApps(r.apps);
				else if (r.result === "error" && r.message.includes("unknown variant")) setUnsupported(true);
				else setApps([]);
			},
			() => setApps([]),
		);
	}, [machine.id]);
	const done = (r: { state: string; message?: string; credential?: CredInfo }) => {
		const s = store();
		if (s) forgetAzureFlow(s, machine.id);
		setChoosing(null);
		setFlowId(null);
		if (r.state === "connected") toast(`Connected Azure ${r.credential?.label ?? r.credential?.name ?? ""}`.trim());
		else if (r.state === "removed") toast(r.message ?? "Disconnected");
		else if (r.state === "failed") setFailed(r.message ?? "Azure did not connect.");
		void reload();
	};
	// After Microsoft's sign-in (or while it is open elsewhere): where the flow is.
	useEffect(() => {
		if (!flowId) return;
		let gone = false;
		const tick = async () => {
			const r = await dine.request(machine, { op: "azure_connect_status", id: flowId }).catch(() => null);
			if (gone || !r) return;
			if (r.result === "error") {
				const s = store();
				if (s) forgetAzureFlow(s, machine.id);
				setFlowId(null);
				return;
			}
			if (r.result !== "azure_connect_state") return;
			if (r.state === "choose") setChoosing({ id: r.id, tenant: r.tenant, account: r.account, subscriptions: r.subscriptions ?? [], roles: r.roles ?? [] });
			else if (r.state !== "signin") done(r);
		};
		void tick();
		const t = setInterval(() => void tick(), 3000);
		return () => {
			gone = true;
			clearInterval(t);
		};
	}, [flowId, !!choosing]);
	if (unsupported) return null;
	const app = apps?.[0];
	return (
		<SettingsCard
			mark={<ServiceLogo kind="azure" size={18} />}
			title="Azure"
			badges={<TagBadges tags={allTags(list)} />}
			summary={list.length ? (list.length === 1 ? "1 account" : `${list.length} accounts`) : "One sign-in; no client secret, the role you pick only"}
			status={choosing ? <Status tone="needs">Choose a role</Status> : list.length ? <Status tone="ok">Connected</Status> : <Status tone="off">Not connected</Status>}
			remember={{ page: "connectors", group: "azure" }}
		>
			{list.length > 0 && (
				<SettingsRows tree label="Azure accounts">
					{list.map((c) => (
						<AzureAccountRow key={c.id ?? c.name} dine={dine} machine={machine} c={c} reload={reload} />
					))}
				</SettingsRows>
			)}
			<div class="scard-pad">
				{apps === null ? (
					<span class="skeleton" style="height: 40px" />
				) : choosing && app ? (
					<ChoosePanel dine={dine} machine={machine} app={app} c={choosing} onDone={done} onCancel={() => done({ state: "cancelled" })} />
				) : failed ? (
					<div class="panel conn-picker" role="status">
						<h3 class="panel-title">
							<ServiceLogo kind="azure" size={16} />
							Azure did not connect
						</h3>
						<p class="row-note cred-note is-invalid">
							<Icon.alert size={14} />
							{failed}
						</p>
						<div class="panel-actions">
							<Button class="btn-quiet" onClick={() => setFailed(null)}>
								Close
							</Button>
						</div>
					</div>
				) : !app ? (
					<AppSetup dine={dine} machine={machine} apps={apps} owner={owner} onSet={setApps} />
				) : picking ? (
					<div class="panel conn-picker">
						<h3 class="panel-title">
							<ServiceLogo kind="azure" size={16} />
							Sign in to Microsoft
						</h3>
						<p class="hint">Microsoft asks you to let dine's app {app.label} act as you on Azure Resource Manager, for this sign-in only. Then you pick one subscription or resource group and one role; dine gives its app that role there and forgets your sign-in. Giving roles needs Owner, User Access Administrator or Role Based Access Control Administrator there.</p>
						<details class="conn-advanced">
							<summary>Advanced</summary>
							<div class="field">
								<label for="az-tenant">Directory (optional)</label>
								<input id="az-tenant" class="input mono" autoCapitalize="off" autoComplete="off" spellcheck={false} value={tenant} onInput={(e) => setTenant(e.currentTarget.value)} placeholder="example.onmicrosoft.com" />
								<p class="hint">Its id or domain, for a personal Microsoft account or a guest: by default you sign in to your work or school account's own.</p>
							</div>
						</details>
						<div class="panel-actions">
							<Button class="btn-primary" icon={Icon.open} busy={busy} why={owner ? undefined : "Only the owner connects cloud accounts"} onClick={() => void act(() => signIn(dine, machine, { app: app.id, ...(tenant.trim() ? { tenant: tenant.trim() } : {}) }))}>
								Continue to Microsoft
							</Button>
							<Button class="btn-quiet" onClick={() => setPicking(false)}>
								Cancel
							</Button>
						</div>
					</div>
				) : (
					<>
						{!list.length && <p class="hint">One sign-in: pick a subscription or resource group and a role, and agents you grant get hour-long tokens for that role only. No secret is made or pasted, and sandboxes only see placeholders.</p>}
						<ButtonGroup>
							<Button class={list.length ? "btn-quiet" : "btn-primary"} icon={list.length ? Icon.plus : Icon.plug} why={owner ? undefined : "Only the owner connects cloud accounts"} onClick={() => setPicking(true)}>
								{list.length ? "Connect another account" : "Connect Azure"}
							</Button>
						</ButtonGroup>
					</>
				)}
				{app && !choosing && <AppSetup dine={dine} machine={machine} apps={apps ?? []} owner={owner} onSet={setApps} />}
			</div>
		</SettingsCard>
	);
}

/**
 * /connectors/callback for a Connect Azure this browser did not begin
 * (`dine connect azure` printed the link): each online machine is offered the
 * answer, and only the one that issued the state takes it. Resolves with why
 * not, or null once it went to Connectors.
 */
export async function finishAzureElsewhere(dine: Dine, answer: { state: string; code?: string | null; error?: string | null }): Promise<string | null> {
	for (let wait = 0; wait < 20; wait++) {
		const online = [...dine.states.values()].filter((s) => s.link === "online");
		for (const s of online) {
			const r = await dine.request(s.machine, { op: "connect_finish", state: answer.state, ...(answer.code ? { code: answer.code } : {}), ...(answer.error ? { error: answer.error } : {}) }).catch(() => null);
			if (!r || r.result !== "azure_connect_state") continue;
			const st = store();
			if (st && r.state === "choose") rememberAzureFlow(st, s.machine.id, r.id);
			if (r.state === "failed") return r.message ?? "Azure did not connect.";
			toast(r.state === "choose" ? "Signed in: choose the role here, or in the terminal" : (r.message ?? "Done"));
			goTo({ name: "config", section: "connectors", machine: s.machine.id }, { replace: true });
			return null;
		}
		await new Promise((res) => setTimeout(res, 500));
	}
	return "No machine of this app knows this sign-in. Start again with dine connect azure, or from Settings > Connectors.";
}
