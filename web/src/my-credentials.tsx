// Stored credentials (a signed-in person's own, or all of a machine's for a
// device): add or replace a token, see its name, the hosts it goes to and
// when it was set, choose whether new agents get it, and remove it. The
// value is never shown or read back.

import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { ago } from "./changes-view";
import { ConfirmButton } from "./confirm";
import { Combobox } from "./combobox";
import { newAccountName, providerGroups } from "./cred-groups";
import { credLabel, needsAttention, sameAccounts } from "./cred-identity";
import { credAddRequest, credFields, formProblem, type CredField, type CredForm } from "./cred-form";
import { CRED_KINDS, CRED_PRESETS, CUSTOM } from "./cred-presets";
import type { Dine } from "./dine";
import { Detail, MenuButton, SettingsCard, SettingsRow, SettingsRows, Status } from "./settings-row";
import { goTo, Link } from "./link";
import type { View } from "./view";
import { inPlainWords } from "./machine-error";
import type { CredInfo, MachineInfo } from "./types";
import { Button, CredFace, CredIcon, Icon, toast } from "./ui";
import { ServiceLogo } from "./logos/logo";
import { oauthLine, scopeTag } from "./agent-defs";
import { allTags, withTag } from "./cred-tags";
import { CredEditProvider, useCredEdit } from "./cred-edit";
import { TagBadges } from "./tag-badges";
import { expiry } from "./cloudflare-view";
import { ExpiryBadge } from "./expiry-badge";
import { AddKube, KubeRow } from "./kube-cluster";
import { AddDb, DbRow, useMachineNets, type DbTestResult } from "./db-cred";
import { dbTestWords, knownNetworks } from "./db-view";
import { AddSsh, SshRow } from "./ssh-key";
import { AddAws, AddAzure, AddGcp, CloudRow } from "./cloud-account";
import "./workflows.css";

export function MyCredentials({ dine, machine, head }: { dine: Dine; machine: MachineInfo; head: (action: ComponentChildren) => ComponentChildren }) {
	const [creds, setCreds] = useState<CredInfo[] | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	// The form shows only once a kind is chosen from Add credential, or Change is pressed.
	const [start, setStart] = useState<{ kind: string; name: string; n: number; edit?: CredInfo } | null>(null);
	const [addKube, setAddKube] = useState(false);
	const [addDb, setAddDb] = useState(false);
	const nets = useMachineNets(dine);
	const [addSsh, setAddSsh] = useState(false);
	// The cloud provider whose Add panel is open.
	const [addCloud, setAddCloud] = useState<"aws" | "gcp" | "azure" | null>(null);
	const n = useRef(0);
	const begin = (kind: string, name: string, edit?: CredInfo) => setStart({ kind, name, edit, n: ++n.current });
	const names = (creds ?? []).map((c) => c.name);
	const same = sameAccounts(creds ?? []);
	const connectors = { name: "config", section: "connectors", machine: machine.id } as const;
	// The tag the list is narrowed to; null shows every credential.
	const [tag, setTag] = useState<string | null>(null);
	const tags = allTags(creds ?? []);
	const shown = withTag(creds ?? [], tags.includes(tag ?? "") ? tag : null);

	const load = () =>
		dine.request(machine, { op: "cred_list" }).then(
			(r) => (r.result === "credentials" ? (setCreds(r.credentials), setError(null)) : setError(r.result === "error" ? r.message : "unexpected reply")),
			(e) => setError(String(e)),
		);
	useEffect(() => void load(), [machine.id]);

	const run = async (p: Promise<{ result: string; message?: string }>, said: string) => {
		setBusy(true);
		try {
			const r = await p;
			if (r.result === "error") throw new Error(r.message);
			toast(said);
			await load();
			return true;
		} catch (e) {
			// Read the list back, so a switch shown at once returns to what the machine keeps.
			await load();
			setError(inPlainWords(e instanceof Error ? e.message : String(e), machine.name));
			return false;
		} finally {
			setBusy(false);
		}
	};

	const setDefault = (c: CredInfo, on: boolean) => {
		// Shown at once; the list read back after the change (or the error) corrects it.
		setCreds((l) => l && l.map((x) => (x === c ? { ...x, grant_by_default: on } : x)));
		void run(dine.request(machine, { op: "cred_default", name: c.id ?? c.name, on }), on ? `New agents get ${credLabel(c).title}` : `New agents do not get ${credLabel(c).title}`);
	};

	/** Logs in to database `c` from machine `id`, which must be on its network. */
	const testDb = async (c: CredInfo, id: string): Promise<DbTestResult> => {
		const m = dine.states.get(id)?.machine ?? machine;
		try {
			const r = await dine.request(m, { op: "db_test", name: c.id ?? c.name });
			if (r.result === "db_tested") return { from: m.name, report: dbTestWords(r.report) };
			return { from: m.name, error: inPlainWords(r.result === "error" ? r.message : "unexpected reply", m.name) };
		} catch (e) {
			return { from: m.name, error: inPlainWords(e instanceof Error ? e.message : String(e), m.name) };
		}
	};

	const kinds = [
		...CRED_KINDS.map((k) => ({
			key: k.value,
			label: k.label,
			detail: k.detail,
			mark: <CredIcon c={{ name: k.value, env: CRED_PRESETS[k.value]?.env ?? "", hosts: CRED_PRESETS[k.value]?.hosts ?? [] }} size={16} />,
			onSelect: () => begin(k.value, k.value === CUSTOM ? "" : names.includes(k.value) ? newAccountName(k.value, names) : k.value),
		})),
		{ key: "kubernetes", label: "Kubernetes cluster", detail: "A kubeconfig context, used through this machine", mark: <ServiceLogo kind="kubernetes" size={16} />, onSelect: () => (setStart(null), setAddDb(false), setAddSsh(false), setAddCloud(null), setAddKube(true)) },
		{ key: "database", label: "Database", detail: "A Postgres, queried through a machine on its network", mark: <ServiceLogo kind="postgres" size={16} />, onSelect: () => (setStart(null), setAddKube(false), setAddSsh(false), setAddCloud(null), setAddDb(true)) },
		{ key: "ssh", label: "SSH key", detail: "Generated or imported; the machine makes the logins", mark: <ServiceLogo kind="ssh" size={16} />, onSelect: () => (setStart(null), setAddKube(false), setAddDb(false), setAddCloud(null), setAddSsh(true)) },
		...(
			[
				["aws", "AWS account", "An access key, optionally assuming a role; dine signs for agents"],
				["gcp", "Google Cloud service account", "A service account's JSON key; dine mints short-lived tokens"],
				["azure", "Azure service principal", "A client secret; dine mints short-lived tokens"],
			] as const
		).map(([provider, label, detail]) => ({ key: provider, label, detail, mark: <ServiceLogo kind={provider} size={16} />, onSelect: () => (setStart(null), setAddKube(false), setAddDb(false), setAddSsh(false), setAddCloud(provider)) })),
		{ key: "google", label: "Google account", detail: "Connected with OAuth in Connectors", mark: <ServiceLogo kind="google" size={16} />, onSelect: () => goTo(connectors) },
	];

	return (
		<CredEditProvider dine={dine} machine={machine} creds={creds ?? []} reload={load}>
		<section class="section cred-page">
			{head(<MenuButton primary label="Add credential" icon={Icon.plus} items={kinds} />)}
			{error && (
				<p class="error-text section-error" role="alert">
					{error}
				</p>
			)}
			{creds === null && <span class="skeleton" style="height: 160px" />}
			{creds && creds.length === 0 && (
				<div class="panel empty-panel">
					<Icon.key size={20} />
					<p class="hint">None stored. Agents get only what is listed here.</p>
				</div>
			)}
			{addKube && (
				<AddKube
					dine={dine}
					machine={machine}
					onStored={async () => {
						await load();
						setAddKube(false);
					}}
					onCancel={() => setAddKube(false)}
				/>
			)}
			{addDb && (
				<AddDb
					dine={dine}
					machine={machine}
					networks={knownNetworks(nets)}
					onStored={async () => {
						await load();
						setAddDb(false);
					}}
					onCancel={() => setAddDb(false)}
				/>
			)}
			{addSsh && <AddSsh dine={dine} machine={machine} taken={names} onStored={load} onDone={() => setAddSsh(false)} />}
			{addCloud &&
				(() => {
					const Add = addCloud === "aws" ? AddAws : addCloud === "gcp" ? AddGcp : AddAzure;
					return (
						<Add
							key={addCloud}
							dine={dine}
							machine={machine}
							onStored={async () => {
								await load();
								setAddCloud(null);
							}}
							onCancel={() => setAddCloud(null)}
						/>
					);
				})()}
			{start && (
				<AddCredential
					key={start.n}
					dine={dine}
					machine={machine}
					kind={start.kind}
					name={start.name}
					edit={start.edit}
					onStored={async () => {
						await load();
						setStart(null);
					}}
					onCancel={() => setStart(null)}
				/>
			)}
			{tags.length > 0 && (
				<div class="cred-filter" role="group" aria-label="Show credentials tagged">
					{[null, ...tags].map((t) => (
						<button key={t ?? ""} type="button" class="tag-pill" aria-pressed={(tags.includes(tag ?? "") ? tag : null) === t} onClick={(e) => (setTag(t), e.currentTarget.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" }))}>
							{t ?? "All"}
						</button>
					))}
				</div>
			)}
			{creds && creds.length > 0 && (
				<div class="scard-list">
					{providerGroups(shown).map((g) => {
						const bad = g.creds.filter((c) => needsAttention(c)).length;
						const soon = g.creds.filter((c) => expiry(c.connection?.expires, Date.now() / 1000)?.tone === "soon").length;
						const on = g.creds.filter((c) => c.grant_by_default ?? true).length;
						return (
							<SettingsCard
								key={g.key}
								mark={<ServiceLogo kind={g.mark} />}
								title={g.label}
								badges={<TagBadges tags={allTags(g.creds)} />}
								summary={`${count(g.creds.length, "credential")} · ${on === 0 ? "none" : on === g.creds.length ? "all" : on} for new agents`}
								status={bad ? <Status tone="bad">{bad === 1 ? "1 needs attention" : `${bad} need attention`}</Status> : soon ? <Status tone="needs">{soon === 1 ? "1 token expires soon" : `${soon} tokens expire soon`}</Status> : undefined}
								remember={{ page: "credentials", group: g.key }}
							>
								<SettingsRows toggle="New agents" head={false} tree label={`${g.label} credentials`}>
									{g.creds.map((c) =>
										c.ssh ? (
											<SshRow
												key={c.id ?? c.name}
												dine={dine}
												machine={machine}
												c={c}
												k={c.ssh}
												busy={busy}
												toggle={<DefaultSwitch c={c} busy={busy} onDefault={(on) => setDefault(c, on)} />}
												run={run}
											/>
										) : c.kube ? (
											<KubeRow
												key={c.id ?? c.name}
												c={c}
												k={c.kube}
												busy={busy}
												toggle={<DefaultSwitch c={c} busy={busy} onDefault={(on) => setDefault(c, on)} />}
												onLimits={(namespaces, read_only) => run(dine.request(machine, { op: "kube_limits", name: c.id ?? c.name, namespaces, read_only }), `Changed what agents may do on ${c.name}`)}
												onRemove={() => void run(dine.request(machine, { op: "cred_remove", name: c.id ?? c.name }), `Removed ${c.name}`)}
											/>
										) : c.db ? (
											<DbRow
												key={c.id ?? c.name}
												c={c}
												d={c.db}
												busy={busy}
												machines={nets}
												here={machine.id}
												toggle={<DefaultSwitch c={c} busy={busy} onDefault={(on) => setDefault(c, on)} />}
												onGuard={(read_only, ms) => run(dine.request(machine, { op: "db_guard", name: c.id ?? c.name, read_only, ...(ms ? { statement_timeout_ms: ms } : {}) }), `Changed what agents may do on ${c.name}`)}
												onTest={(id) => testDb(c, id)}
												onRemove={() => void run(dine.request(machine, { op: "cred_remove", name: c.id ?? c.name }), `Removed ${c.name}`)}
											/>
										) : c.cloud ? (
											<CloudRow
												key={c.id ?? c.name}
												c={c}
												s={c.cloud}
												busy={busy}
												toggle={<DefaultSwitch c={c} busy={busy} onDefault={(on) => setDefault(c, on)} />}
												onRemove={() => void run(dine.request(machine, { op: "cred_remove", name: c.id ?? c.name }), `Removed ${c.name}`)}
											/>
										) : (
										<CredRow
											key={c.id ?? c.name}
											c={c}
											busy={busy}
											twin={same.get(c.id || c.name)}
											connectors={connectors}
											onDefault={(on) => setDefault(c, on)}
											onChange={() => begin(CUSTOM, c.name, c)}
											onCheck={() => void run(dine.request(machine, { op: "cred_check", name: c.id ?? c.name }), `Checked ${credLabel(c).title}`)}
											onRemove={() => void run(dine.request(machine, { op: "cred_remove", name: c.id ?? c.name }), `Removed ${credLabel(c).title}`)}
										/>
										),
									)}
								</SettingsRows>
							</SettingsCard>
						);
					})}
				</div>
			)}
		</section>
		</CredEditProvider>
	);
}

const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;

/** One stored credential: whose it is and one short line; everything else in its details. */
function CredRow({ c, busy, twin, connectors, onDefault, onChange, onCheck, onRemove }: { c: CredInfo; busy: boolean; twin?: string; connectors: View; onDefault: (on: boolean) => void; onChange: () => void; onCheck: () => void; onRemove: () => void }) {
	const l = credLabel(c);
	const e = useCredEdit(c, l.who);
	const conn = c.connection;
	// Without the service: the card already names it.
	const line = conn ? [conn.named, conn.access].filter(Boolean).join(" · ") : [l.who === c.name ? l.account : c.name, count(c.hosts.length, "host")].filter(Boolean).join(" · ");
	const tag = c.oauth ? scopeTag(c.oauth.scopes) : null;
	return (
		<SettingsRow
			mark={<CredFace c={c} />}
			title={e.title}
			badges={
				<>
					{/* An expired token says so in its end-date badge instead. */}
					{(conn ? conn.needs_reconnect || c.oauth?.error : l.state === "invalid" || c.oauth?.error) && <span class="badge cred-bad">{conn ? "Needs reconnecting" : "Invalid"}</span>}
					{conn && <ExpiryBadge expires={conn.expires} />}
					{!conn && tag && (tag === "read-only" ? <span class="badge cred-ro">Read-only</span> : <span class="badge cred-bad">Can change</span>)}
					{e.tags}
				</>
			}
			toggle={<DefaultSwitch c={c} busy={busy} onDefault={onDefault} />}
			pencil={e.pencil}
			editor={e.editor}
			actions={
				conn ? (
					<Link to={connectors} class="srow-managed link">
						Managed in Connectors
					</Link>
				) : (
					<>
						{editable(c) && !c.oauth && (
							<Button type="button" class="btn-quiet" disabled={busy} aria-label={`Change ${l.title}`} onClick={onChange} icon={Icon.pencil}>
								Change
							</Button>
						)}
						{(c.identity?.kind === "github" || c.identity?.kind === "anthropic_key") && (
							<Button type="button" class="btn-quiet" disabled={busy} aria-label={`Check ${l.title} again`} title="Ask the service again which account this is" onClick={onCheck} icon={Icon.refresh}>
								Check
							</Button>
						)}
						<ConfirmButton class="btn-quiet" disabled={busy} label={`Remove ${l.title}`} confirm="Remove?" onConfirm={onRemove} icon={Icon.trash}>
							Remove
						</ConfirmButton>
					</>
				)
			}
			details={
				<dl class="srow-dl">
					{l.note && <Detail name={l.state === "unchecked" || l.state === "ok" ? "Note" : "Problem"}>{l.note}</Detail>}
					{c.oauth?.error && <Detail name="Problem">{c.oauth.error}</Detail>}
					<Detail name="Name">{c.name}</Detail>
					{l.ending && <Detail name="Token">{l.ending}</Detail>}
					<Detail name="Sandboxes see">
						<code class="mono">${c.env}</code>, a placeholder
					</Detail>
					<Detail name="Real value goes to">{c.hosts.join(", ")}</Detail>
					{(c.headers ?? []).length > 0 && <Detail name="Only in">{(c.headers ?? []).join(", ")}</Detail>}
					{c.oauth && <Detail name="Access">{oauthLine(c.oauth)}</Detail>}
					{c.added ? <Detail name="Stored">{ago(c.added)}</Detail> : null}
					{twin && <Detail name="Same account as">{twin}</Detail>}
				</dl>
			}
		>
			<span class="row-sub">{[e.sub, line].filter(Boolean).join(" · ")}</span>
		</SettingsRow>
	);
}

/** Whether new agents get `c` when their credentials are not chosen. */
function DefaultSwitch({ c, busy, onDefault }: { c: CredInfo; busy: boolean; onDefault: (on: boolean) => void }) {
	return <input type="checkbox" class="switch" aria-label={`New agents get ${credLabel(c).title}`} title="Whether agents get it when their credentials are not chosen" checked={c.grant_by_default ?? true} disabled={busy || c.grant_by_default === undefined} onChange={(e) => onDefault(e.currentTarget.checked)} />;
}

/** A credential whose variable and hosts its owner chose: not an agent's own sign-in. */
const editable = (c: CredInfo) => !Object.values(CRED_PRESETS).some((p) => p.fixed && p.env === c.env);

/**
 * Stores a token as a named credential. `kind` and `name` are where it
 * starts; a new `key` starts it over. With `edit`, it changes that stored
 * credential: its variable, hosts and headers, and its value only when a new
 * one is pasted. Not a `<form>`, so it can sit inside one.
 */
export function AddCredential({ dine, machine, kind: k0, name: n0, edit, onStored, onCancel }: { dine: Dine; machine: MachineInfo; kind: string; name: string; edit?: CredInfo; onStored: (name: string, env: string) => unknown; onCancel?: () => void }) {
	const fill = (k: string) => {
		const p = CRED_PRESETS[k];
		return { env: p?.env ?? "", hosts: (p?.hosts ?? []).join(", "), headers: (p?.headers ?? []).join(", ") };
	};
	const [kind, setKind] = useState(edit ? CUSTOM : k0);
	const [name, setName] = useState(edit ? edit.name : n0);
	const [where, setWhere] = useState(edit ? { env: edit.env, hosts: edit.hosts.join(", "), headers: (edit.headers ?? []).join(", ") } : fill(k0));
	const [value, setValue] = useState("");
	const [tried, setTried] = useState(false);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const panel = useRef<HTMLDivElement>(null);
	useEffect(() => {
		if (edit) panel.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
	}, []);
	const fixed = !!CRED_PRESETS[kind]?.fixed;
	const form: CredForm = { kind, name, value, keep: !!edit && !value.trim(), ...(fixed ? {} : where) };
	const problem = formProblem(form);
	const { env, hosts, headers } = credFields(form);
	// A field's problem shows once it holds something, or after Store was pressed.
	const shown = problem && (tried || (problem.field === "value" ? false : problem.field === "name" ? !!name.trim() : !!where[problem.field as keyof typeof where]?.trim())) ? problem : null;
	const invalid = (f: CredField) => (shown?.field === f ? { "aria-invalid": true, "aria-describedby": "my-cred-problem" } : {});
	const store = async () => {
		setTried(true);
		if (problem || busy) return;
		setBusy(true);
		try {
			const r = await dine.request(machine, credAddRequest(form));
			if (r.result === "error") throw new Error(r.message);
			// The machine checked whose it is while storing it: say so.
			const listed = await dine.request(machine, { op: "cred_list" }).catch(() => null);
			const stored = listed?.result === "credentials" ? listed.credentials.find((c) => c.name === name.trim()) : undefined;
			const l = stored ? credLabel(stored) : null;
			toast(`${edit ? "Changed" : "Stored"} ${name.trim()} on ${machine.name}${l && l.title !== name.trim() ? `: ${l.title}` : ""}`);
			setValue("");
			setTried(false);
			setError(l?.state === "invalid" ? l.note : null);
			await onStored(name.trim(), env);
		} catch (err) {
			setError(inPlainWords(err instanceof Error ? err.message : String(err), machine.name));
		} finally {
			setBusy(false);
		}
	};
	const problemLine = (f: CredField) =>
		shown?.field === f && (
			<div class="field-error" id="my-cred-problem">
				<p role="alert">
					<Icon.alert size={16} />
					{shown.message}
				</p>
			</div>
		);
	const set = (k: keyof typeof where) => (e: { currentTarget: HTMLInputElement }) => {
		const v = e.currentTarget.value;
		setWhere((w) => ({ ...w, [k]: v }));
	};
	const plain = { autoCapitalize: "off", autoCorrect: "off", spellcheck: false } as const;
	return (
		<div
			class="panel"
			ref={panel}
			onKeyDown={(e) => {
				if (e.key === "Enter" && e.target instanceof HTMLInputElement) {
					e.preventDefault();
					void store();
				}
			}}
		>
			<h3 class="panel-title">
				{edit ? <Icon.pencil size={16} /> : <Icon.plus size={16} />}
				{edit ? `Change ${edit.name}` : "Add or replace a credential"}
			</h3>
			{error && (
				<p class="error-text section-error" role="alert">
					{error}
				</p>
			)}
			{!edit && (
				<div class="field">
					<label for="my-cred-kind">
						<Icon.kind size={14} />
						Kind
					</label>
					<Combobox
						id="my-cred-kind"
						label="Kind"
						value={kind}
						options={CRED_KINDS}
						onChange={(next) => {
							if (!name.trim() || name.trim() === kind) setName(next === CUSTOM ? "" : next);
							setKind(next);
							setWhere(fill(next));
						}}
					/>
				</div>
			)}
			<div class="field-pair">
				<div class="field">
					<label for="my-cred-name">
						<Icon.tag size={14} />
						Name
					</label>
					<input id="my-cred-name" class="input" value={name} readOnly={!!edit} onInput={(e) => setName(e.currentTarget.value)} placeholder="grafana" {...plain} {...invalid("name")} />
					{problemLine("name")}
				</div>
				{!fixed && (
					<div class="field">
						<label for="my-cred-env">
							<Icon.hash size={14} />
							Environment variable
						</label>
						<input id="my-cred-env" class="input mono" value={where.env} onInput={set("env")} placeholder="GRAFANA_CLOUD_API_KEY" {...plain} {...invalid("env")} />
						{problemLine("env")}
					</div>
				)}
			</div>
			{!fixed && (
				<div class="field-pair">
					<div class="field">
						<label for="my-cred-hosts">
							<Icon.globe size={14} />
							Hosts the real value is sent to
						</label>
						<input id="my-cred-hosts" class="input mono" value={where.hosts} onInput={set("hosts")} placeholder="api.example.com, *.example.net" {...plain} {...invalid("hosts")} />
						{problemLine("hosts")}
					</div>
					<div class="field">
						<label for="my-cred-headers">
							<Icon.list size={14} />
							Header it is sent in
						</label>
						<input id="my-cred-headers" class="input mono" value={where.headers} onInput={set("headers")} placeholder="Any header" {...plain} {...invalid("headers")} />
						{problemLine("headers")}
					</div>
				</div>
			)}
			<div class="field">
				<label for="my-cred-value">
					<Icon.lock size={14} />
					Token
				</label>
				<input id="my-cred-value" class="input" type="password" value={value} onInput={(e) => setValue(e.currentTarget.value)} placeholder={edit ? "Leave empty to keep the stored token" : "Paste the token"} autoComplete="off" {...invalid("value")} />
				{problemLine("value")}
			</div>
			<div class="cred-form-actions">
				<Button class="btn-primary btn-solid" type="button" disabled={busy} onClick={() => void store()} busy={busy} icon={Icon.save}>
					{edit ? "Save" : "Store"}
				</Button>
				{onCancel && (
					<Button class="btn-quiet" type="button" onClick={onCancel} icon={Icon.close}>
						Cancel
					</Button>
				)}
			</div>
			<p class="hint">
				Kept only on {machine.name}. Sandboxes see <code>${env || "VAR"}</code> as a placeholder; the real value is swapped in only on requests to {hosts.length ? hosts.join(", ") : "the hosts above"}
				{headers.length ? `, in ${headers.join(", ")}` : ""}. Programs write the header as the service wants it (for example <code>Authorization: Bearer ${env || "VAR"}</code>); only the placeholder is replaced.{" "}
				{edit ? "Whether new agents get it stays as set." : "New agents do not get it until you switch it on. A name you already use is replaced."}
			</p>
		</div>
	);
}
