// Databases on the Credentials page: one row per database (where it is, its
// network, TLS and guard), its guard changed in place, a test run from a
// machine on its network, and the panel that adds one. The password goes to
// the machine once and is never shown or sent back.

import { useEffect, useRef, useState } from "preact/hooks";
import { ago } from "./changes-view";
import { ConfirmButton } from "./confirm";
import { dbAddRequest, dbLine, dbTarget, dbTestMachines, dbTls, dbTlsWords, dbVar, parseTimeout, type DbEngine, type MachineNets, type SslMode } from "./db-view";
import { useCredEdit } from "./cred-edit";
import type { Dine } from "./dine";
import { inPlainWords } from "./machine-error";
import { Segmented } from "./segmented";
import { Detail, MenuButton, SettingsRow } from "./settings-row";
import type { CredInfo, DbInfo, MachineInfo } from "./types";
import { Button, CredIcon, Icon, toast } from "./ui";

/** Every machine of the fleet and the networks it is on, asked of each once it is online; null for one that has not answered. */
export function useMachineNets(dine: Dine): MachineNets[] {
	const ms = [...dine.states.values()];
	const [nets, setNets] = useState<Record<string, string[]>>({});
	const online = ms.filter((s) => s.link === "online").map((s) => s.machine.id);
	useEffect(() => {
		for (const s of ms.filter((x) => x.link === "online" && !(x.machine.id in nets)))
			void dine
				.request(s.machine, { op: "machine_settings_get" })
				.then((r) => r.result === "machine_settings" && setNets((n) => ({ ...n, [s.machine.id]: (r.settings.networks ?? []).map((x) => x.name) })))
				.catch(() => {});
	}, [online.join(" ")]);
	return ms.map((s) => ({ id: s.machine.id, name: s.machine.name, networks: nets[s.machine.id] ?? null }));
}

/** What a test found, or why it could not log in. */
export type DbTestResult = { from: string; report: string } | { from: string; error: string };

/** One database: where it is and how it is guarded, with the guard changeable in its details. */
export function DbRow({ c, d, busy, toggle, machines: fleet, here, onGuard, onTest, onRemove }: { c: CredInfo; d: DbInfo; busy: boolean; toggle: preact.ComponentChildren; machines: MachineNets[]; here: string; onGuard: (readOnly: boolean, ms: number | undefined) => Promise<boolean>; onTest: (machine: string) => Promise<DbTestResult>; onRemove: () => void }) {
	const e = useCredEdit(c, c.name);
	const [testing, setTesting] = useState<string | null>(null);
	const [result, setResult] = useState<DbTestResult | null>(null);
	const machines = dbTestMachines(d.network, fleet, here);
	const on = machines.filter((m) => m.on).map((m) => m.name);
	const test = async (id: string, name: string) => {
		setTesting(name);
		setResult(null);
		setResult(await onTest(id));
		setTesting(null);
	};
	return (
		<SettingsRow
			mark={<CredIcon c={c} />}
			title={e.title}
			badges={
				<>
					{d.read_only ? <span class="badge cred-ro">Read-only</span> : <span class="badge cred-bad">Agents may write</span>}
					{e.tags}
				</>
			}
			toggle={toggle}
			pencil={e.pencil}
			editor={e.editor}
			actions={
				<>
					<MenuButton label="Test" icon={Icon.pass} items={machines.map((m) => ({ key: m.id, label: `From ${m.name}`, detail: m.detail, mark: <Icon.server size={16} />, onSelect: () => void test(m.id, m.name) }))} />
					<ConfirmButton class="btn-quiet" disabled={busy} label={`Remove ${c.name}`} confirm="Remove?" onConfirm={onRemove} icon={Icon.trash}>
						Remove
					</ConfirmButton>
				</>
			}
			details={
				<dl class="srow-dl">
					<Detail name="Connects to">
						<code class="mono">{dbTarget(d)}</code>, Postgres
					</Detail>
					<Detail name="Network">
						{d.network}: {on.length ? `agents granted it start on ${on.join(", ")}` : "no machine of the fleet is on it yet, so agents granted it cannot start"}
					</Detail>
					<Detail name="TLS">
						{dbTls(d)}: {dbTlsWords(d)}
					</Detail>
					<Detail name="Guard">
						<GuardField d={d} busy={busy} onSave={onGuard} />
					</Detail>
					<Detail name="Sandboxes see">
						<code class="mono">${dbVar(c.name)}</code>, through the machine's proxy with a placeholder password
					</Detail>
					{c.added ? <Detail name="Stored">{ago(c.added)}</Detail> : null}
				</dl>
			}
		>
			{e.sub && <span class="row-sub">{e.sub}</span>}
			<span class="row-sub">{dbLine(d)}</span>
			{testing && (
				<span class="row-sub" role="status">
					Testing from {testing}
				</span>
			)}
			{result && (
				<span class={`row-sub db-test${"error" in result ? " error-text" : ""}`} role="status">
					{result.from}: {"error" in result ? result.error : result.report}
				</span>
			)}
		</SettingsRow>
	);
}

/** The read-only switch and statement timeout, saved together. */
function GuardField({ d, busy, onSave }: { d: DbInfo; busy: boolean; onSave: (readOnly: boolean, ms: number | undefined) => Promise<boolean> }) {
	const kept = d.statement_timeout_ms ? String(Math.ceil(d.statement_timeout_ms / 1000)) : "";
	const [readOnly, setReadOnly] = useState(d.read_only);
	const [text, setText] = useState(kept);
	useEffect(() => (setReadOnly(d.read_only), setText(kept)), [d.read_only, kept]);
	const t = parseTimeout(text);
	const changed = readOnly !== d.read_only || text.trim() !== kept;
	return (
		<span class="kube-limits">
			<label class="db-switch">
				<input type="checkbox" class="switch" checked={readOnly} onChange={(e) => setReadOnly(e.currentTarget.checked)} />
				Read-only
			</label>
			<input class="input mono db-seconds" inputMode="numeric" aria-label="Statement timeout in seconds" placeholder="No timeout" value={text} onInput={(e) => setText(e.currentTarget.value)} aria-invalid={t.problem ? true : undefined} />
			<span class="hint">s per statement</span>
			<Button type="button" class="btn-quiet" disabled={busy || !changed || !!t.problem} onClick={() => void onSave(readOnly, t.ms)}>
				Save
			</Button>
			{t.problem && (
				<span class="field-error" role="alert">
					{t.problem}
				</span>
			)}
		</span>
	);
}

const SSL: { value: SslMode; label: string; words: string }[] = [
	{ value: "verify-full", label: "verify-full", words: "TLS, with the certificate checked against the CA below (default: the public web roots) and the TLS name." },
	{ value: "require", label: "require", words: "TLS without checking whose certificate it is." },
	{ value: "disable", label: "disable", words: "Plain TCP: only for a database at a private address, such as on a WireGuard network." },
];

/** Adds a Postgres: where it is, the network it is reached from, its TLS, the guard, and the role's password, sent once. */
export function AddDb({ dine, machine, networks, onStored, onCancel }: { dine: Dine; machine: MachineInfo; networks: string[]; onStored: () => unknown; onCancel: () => void }) {
	const [f, setF] = useState({ name: "", engine: "postgres" as DbEngine, host: "", port: "", database: "", user: "", password: "", network: networks.length === 1 ? networks[0] : "", sslmode: "verify-full" as SslMode, tlsName: "", ca: "", readOnly: true, timeout: "", tags: "" });
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const file = useRef<HTMLInputElement>(null);
	const set = (k: keyof typeof f) => (e: { currentTarget: HTMLInputElement | HTMLTextAreaElement }) => {
		const v = e.currentTarget.value;
		setF((x) => ({ ...x, [k]: v }));
	};
	const store = async () => {
		const { request, problem } = dbAddRequest(f);
		if (!request) return setError(problem ?? null);
		setBusy(true);
		// The password leaves the page once sent, whatever the answer.
		setF((x) => ({ ...x, password: "" }));
		try {
			const r = await dine.request(machine, request);
			if (r.result === "error") throw new Error(r.message);
			const c = r.result === "credentials" ? r.credentials[0] : undefined;
			toast(`Stored ${c?.name ?? request.name} on ${machine.name}`);
			await onStored();
		} catch (e) {
			setError(inPlainWords(e instanceof Error ? e.message : String(e), machine.name));
		} finally {
			setBusy(false);
		}
	};
	const plain = { autoCapitalize: "off", autoCorrect: "off", spellcheck: false } as const;
	const field = (id: string, icon: preact.ComponentChildren, label: string, k: keyof typeof f, placeholder: string, extra: Record<string, unknown> = {}) => (
		<div class="field">
			<label for={id}>
				{icon}
				{label}
			</label>
			<input id={id} class="input mono" value={f[k] as string} onInput={set(k)} placeholder={placeholder} {...plain} {...extra} />
		</div>
	);
	return (
		<div class="panel">
			<h3 class="panel-title">
				<Icon.plus size={16} />
				Add a database
			</h3>
			{error && (
				<p class="error-text section-error" role="alert">
					{error}
				</p>
			)}
			<p class="hint">
				Give agents a role that can only read, for example <code>CREATE ROLE agents LOGIN PASSWORD '...'; GRANT pg_read_all_data TO agents;</code> The read-only guard below is a second layer, not a substitute.
			</p>
			<div class="field">
				<span class="label">
					<Icon.database size={14} />
					Engine
				</span>
				<Segmented<DbEngine>
					label="Engine"
					value={f.engine}
					options={[
						{ value: "postgres", label: "Postgres" },
						{ value: "mysql", label: "MySQL", disabled: true, title: "Not supported yet" },
					]}
					onChange={(engine) => setF((x) => ({ ...x, engine }))}
				/>
				<p class="hint">MySQL is not supported yet: dine's database proxy speaks Postgres only.</p>
			</div>
			<div class="field-pair">
				{field("db-name", <Icon.tag size={14} />, "Name", "name", "warehouse")}
				{field("db-network", <Icon.network size={14} />, "Network it is reached from", "network", networks[0] ?? "wg-ops", { list: "db-networks" })}
				<datalist id="db-networks">
					{networks.map((n) => (
						<option key={n} value={n} />
					))}
				</datalist>
			</div>
			<div class="field-pair">
				{field("db-host", <Icon.server size={14} />, "Host", "host", "10.20.0.1")}
				{field("db-port", <Icon.port size={14} />, "Port", "port", "5432", { inputMode: "numeric" })}
			</div>
			<div class="field-pair">
				{field("db-database", <Icon.database size={14} />, "Database", "database", "analytics")}
				{field("db-user", <Icon.person size={14} />, "User", "user", "agents")}
			</div>
			<div class="field">
				<label for="db-password">
					<Icon.lock size={14} />
					Password
				</label>
				<input id="db-password" class="input" type="password" value={f.password} onInput={set("password")} placeholder="The role's password" autoComplete="new-password" />
			</div>
			<div class="field">
				<span class="label">
					<Icon.lock size={14} />
					TLS
				</span>
				<Segmented<SslMode> label="TLS" value={f.sslmode} options={SSL.map(({ value, label }) => ({ value, label }))} onChange={(sslmode) => setF((x) => ({ ...x, sslmode }))} />
				<p class="hint">{SSL.find((s) => s.value === f.sslmode)?.words}</p>
			</div>
			{f.sslmode === "verify-full" && (
				<>
					{field("db-tls-name", <Icon.globe size={14} />, "TLS name (optional)", "tlsName", "db.example.com")}
					<p class="hint">The name the certificate is for, when it is not the host: a relay on a private address in front of a managed database, say.</p>
					<div class="field">
						<label for="db-ca">
							<Icon.file size={14} />
							CA certificate (optional)
						</label>
						<textarea id="db-ca" class="textarea mono kube-config" rows={4} value={f.ca} onInput={set("ca")} placeholder="-----BEGIN CERTIFICATE-----, PEM. Empty: the public web roots" {...plain} />
						<div>
							<input
								ref={file}
								type="file"
								class="visually-hidden"
								tabIndex={-1}
								aria-hidden="true"
								onChange={async (e) => {
									const picked = e.currentTarget.files?.[0];
									if (picked) {
										const ca = await picked.text();
										setF((x) => ({ ...x, ca }));
									}
									e.currentTarget.value = "";
								}}
							/>
							<Button type="button" class="btn-quiet" icon={Icon.folder} onClick={() => file.current?.click()}>
								Choose file
							</Button>
						</div>
					</div>
				</>
			)}
			<div class="field-pair">
				<div class="field">
					<span class="label">
						<Icon.lock size={14} />
						Guard
					</span>
					<div class="kube-ro">
						<label class="db-switch">
							<input type="checkbox" class="switch" checked={f.readOnly} onChange={(e) => setF((x) => ({ ...x, readOnly: e.currentTarget.checked }))} />
							Read-only: agents may only read
						</label>
					</div>
				</div>
				{field("db-timeout", <Icon.gauge size={14} />, "Statement timeout, seconds", "timeout", "No timeout", { inputMode: "numeric" })}
			</div>
			{field("db-tags", <Icon.tag size={14} />, "Tags", "tags", "work, finance")}
			<div class="cred-form-actions">
				<Button class="btn-primary btn-solid" type="button" disabled={busy} busy={busy} onClick={() => void store()} icon={Icon.save}>
					Store
				</Button>
				<Button class="btn-quiet" type="button" onClick={onCancel} icon={Icon.close}>
					Cancel
				</Button>
			</div>
			<p class="hint">
				The password is sealed on the control plane and never shown again; sandboxes get a placeholder that only their own proxy accepts. An agent granted it starts only on a machine on its network. New agents do not get it until you switch it on.
			</p>
		</div>
	);
}
