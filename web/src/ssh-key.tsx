// SSH keys on the Credentials page: one row per key (its public key to
// copy, the hosts it may log in to, the host keys pinned for them and the
// signatures the machine made), and the panel that generates or imports
// one. The private key is never shown or sent back; the machine makes
// each sandbox's login itself.

import { masked } from "./cloud-view.ts";
import { useEffect, useRef, useState } from "preact/hooks";
import { ago } from "./changes-view";
import { ConfirmButton } from "./confirm";
import { CopyId } from "./connectors";
import { useCredEdit } from "./cred-edit";
import type { Dine } from "./dine";
import { inPlainWords } from "./machine-error";
import { Segmented } from "./segmented";
import { Detail, SettingsRow } from "./settings-row";
import { needsPassphrase, parseSshHosts, shortKey, sshAddRequest, sshPinRequest, sshUseTarget } from "./ssh-view";
import type { CredInfo, MachineInfo, Request, SshKeyInfo, SshUse } from "./types";
import { Button, CredIcon, Icon, toast } from "./ui";

type Run = (p: Promise<{ result: string; message?: string }>, said: string) => Promise<boolean>;

const plain = { autoCapitalize: "off", autoCorrect: "off", spellcheck: false } as const;

/** One key: its label, hosts and fingerprint; the rest in its details. */
export function SshRow({ dine, machine, c, k, busy, toggle, run }: { dine: Dine; machine: MachineInfo; c: CredInfo; k: SshKeyInfo; busy: boolean; toggle: preact.ComponentChildren; run: Run }) {
	const e = useCredEdit(c, k.label || c.name);
	const name = c.id ?? c.name;
	const send = (req: Request, said: string) => run(dine.request(machine, req), said);
	return (
		<SettingsRow
			mark={<CredIcon c={c} />}
			title={e.title}
			badges={e.tags}
			toggle={toggle}
			pencil={e.pencil}
			editor={e.editor}
			actions={
				<ConfirmButton class="btn-quiet" disabled={busy} label={`Remove ${k.label || c.name}`} confirm="Remove?" onConfirm={() => void send({ op: "cred_remove", name }, `Removed ${k.label || c.name}`)} icon={Icon.trash}>
					Remove
				</ConfirmButton>
			}
			details={
				<dl class="srow-dl">
					<Detail name="Public key">
						<span class="ssh-public">
							<code class="mono">{k.public}</code>
							<CopyId text={k.public} label={`Copy the public key of ${k.label || c.name}`} said="Copied the public key: add it to authorized_keys on the host" />
						</span>
					</Detail>
					<Detail name="Fingerprint">
						<code class="mono">{masked(k.fingerprint)}</code>
					</Detail>
					<Detail name="Hosts">
						<HostsField k={k} busy={busy} onSave={(hosts) => send({ op: "ssh_key_hosts", name, hosts }, `Changed where ${k.label || c.name} logs in`)} />
					</Detail>
					<Detail name="Host keys">
						<KnownHosts k={k} busy={busy} onUnpin={(host, port) => void send({ op: "ssh_key_unpin", name, host, port }, `Unpinned ${host}:${port}`)} onPin={(req) => send(req, `Pinned ${req.host}:${req.port}`)} name={name} />
					</Detail>
					<Detail name="Sandboxes">
						run <code class="mono">ssh user@host</code> as usual: the machine makes each login to the hosts above itself, so the private key, its signatures and the session never enter a sandbox
					</Detail>
					<Detail name="Signatures">
						<Uses dine={dine} machine={machine} name={name} />
					</Detail>
					{c.added ? <Detail name="Stored">{ago(c.added)}</Detail> : null}
				</dl>
			}
		>
			{e.sub && <span class="row-sub">{e.sub}</span>}
			<span class="row-sub">
				{k.hosts.length ? k.hosts.join(", ") : "No hosts yet"}
			</span>
		</SettingsRow>
	);
}

function HostsField({ k, busy, onSave }: { k: SshKeyInfo; busy: boolean; onSave: (hosts: string[]) => Promise<boolean> }) {
	const kept = k.hosts.join(", ");
	const [text, setText] = useState(kept);
	useEffect(() => setText(kept), [kept]);
	const parsed = parseSshHosts(text);
	const changed = !parsed.problem && parsed.hosts.join(", ") !== kept;
	const save = () => void (changed && !busy && onSave(parsed.hosts));
	return (
		<span class="kube-limits">
			<input class="input mono" aria-label="Hosts this key may log in to" placeholder="lab.example.com, git@git.example.org:2222" value={text} onInput={(e) => setText(e.currentTarget.value)} onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), save())} {...plain} aria-invalid={parsed.problem ? true : undefined} />
			<Button type="button" class="btn-quiet" disabled={busy || !changed} onClick={save}>
				Save
			</Button>
			{parsed.problem && (
				<span class="field-error" role="alert">
					{parsed.problem}
				</span>
			)}
		</span>
	);
}

/** The host keys pinned for this key's hosts, each with Unpin, and a form to pin one by pasting it. */
function KnownHosts({ k, name, busy, onUnpin, onPin }: { k: SshKeyInfo; name: string; busy: boolean; onUnpin: (host: string, port: number) => void; onPin: (req: Extract<Request, { op: "ssh_key_pin" }>) => Promise<boolean> }) {
	const [host, setHost] = useState("");
	const [keys, setKeys] = useState("");
	const [problem, setProblem] = useState<string | null>(null);
	const pin = async () => {
		const { request, problem } = sshPinRequest(name, host, keys);
		setProblem(problem ?? null);
		if (request && (await onPin(request))) (setHost(""), setKeys(""));
	};
	return (
		<div class="ssh-known">
			{k.known_hosts.length === 0 ? (
				<p class="hint">None pinned yet. The first login to a host pins the key it shows; paste one here to pin it before that.</p>
			) : (
				<ul class="ssh-known-list">
					{k.known_hosts.map((h) => (
						<li key={`${h.host}:${h.port}:${h.key}`}>
							<span class="ssh-known-what">
								<span class="mono">
									{h.host}:{h.port}
								</span>
								<small>
									<span class="mono" title={h.key}>
										{shortKey(h.key)}
									</span>{" "}
									· {h.from ? `from ${h.from}` : "pasted"}
									{h.at ? ` · ${ago(h.at)}` : ""}
								</small>
							</span>
							<ConfirmButton class="btn-quiet" disabled={busy} label={`Unpin ${h.host}:${h.port}`} confirm="Unpin?" onConfirm={() => onUnpin(h.host, h.port)} icon={Icon.close}>
								Unpin
							</ConfirmButton>
						</li>
					))}
				</ul>
			)}
			<div class="ssh-pin">
				<input class="input mono" aria-label="Host to pin a key for" placeholder="lab.example.com:22" value={host} onInput={(e) => setHost(e.currentTarget.value)} {...plain} />
				<textarea class="textarea mono" rows={2} aria-label="Host key" placeholder="ssh-ed25519 AAAA... (from ssh-keyscan or known_hosts)" value={keys} onInput={(e) => setKeys(e.currentTarget.value)} {...plain} />
				<Button type="button" class="btn-quiet" disabled={busy || !keys.trim()} onClick={() => void pin()} icon={Icon.lock}>
					Pin
				</Button>
				{problem && (
					<span class="field-error" role="alert">
						{problem}
					</span>
				)}
			</div>
		</div>
	);
}

/** The latest signatures the machine made, or refused, with this key. */
function Uses({ dine, machine, name }: { dine: Dine; machine: MachineInfo; name: string }) {
	const [uses, setUses] = useState<SshUse[] | null>(null);
	const [error, setError] = useState<string | null>(null);
	useEffect(() => {
		let live = true;
		dine.request(machine, { op: "ssh_use_list", key: name }).then(
			(r) => live && (r.result === "ssh_uses" ? setUses(r.uses) : setError(r.result === "error" ? r.message : "unexpected reply")),
			(e) => live && setError(String(e)),
		);
		return () => void (live = false);
	}, [machine.id, name]);
	if (error) return <span class="error-text">{inPlainWords(error, machine.name)}</span>;
	if (!uses) return <span class="hint">Reading…</span>;
	if (uses.length === 0) return <span class="hint">None yet. Each login a sandbox makes with this key shows here, refused ones included.</span>;
	// The machine is named as it calls itself; the sandbox by its id, named when a machine here still has it.
	const sandbox = (w: string) => [...dine.states.values()].flatMap((s) => s.workspaces).find((x) => x.id === w)?.name ?? w;
	return (
		<ul class="ssh-uses">
			{uses.map((u, i) => (
				<li key={`${u.at_ms}-${i}`} class={u.refused ? "is-refused" : ""}>
					<span class="ssh-use-mark" aria-hidden="true">
						{u.refused ? <Icon.fail size={14} /> : <Icon.pass size={14} />}
					</span>
					<span class="ssh-known-what">
						<span>
							<span class="mono">{sshUseTarget(u)}</span> · {u.refused ? `refused: ${u.refused}` : "signed"}
						</span>
						<small>
							{sandbox(u.workspace)} on {u.machine} · {ago(Math.floor(u.at_ms / 1000))}
						</small>
					</span>
				</li>
			))}
		</ul>
	);
}

/** Generates a key on the machine, or imports an OpenSSH key file; then shows its public key to copy. */
export function AddSsh({ dine, machine, taken, onStored, onDone }: { dine: Dine; machine: MachineInfo; taken: string[]; onStored: () => unknown; onDone: () => void }) {
	const [mode, setMode] = useState<"generate" | "import">("generate");
	const [label, setLabel] = useState("");
	const [hosts, setHosts] = useState("");
	const [privateKey, setPrivateKey] = useState("");
	const [passphrase, setPassphrase] = useState("");
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [stored, setStored] = useState<CredInfo | null>(null);
	const file = useRef<HTMLInputElement>(null);
	const pass = useRef<HTMLInputElement>(null);
	const store = async () => {
		if (mode === "import" && !privateKey.trim()) return setError("Paste the private key file, or choose it");
		const { request, problem } = sshAddRequest({ label, hosts, privateKey: mode === "import" ? privateKey : "", passphrase }, taken);
		if (!request) return setError(problem ?? null);
		setBusy(true);
		try {
			const r = await dine.request(machine, request);
			if (r.result === "error") throw new Error(r.message);
			if (r.result !== "ssh_key") throw new Error(`unexpected reply ${r.result}`);
			toast(`Stored ${r.key.ssh?.label ?? request.label} on ${machine.name}`);
			// The private key leaves the page once stored.
			setPrivateKey("");
			setPassphrase("");
			setError(null);
			setStored(r.key);
			await onStored();
		} catch (e) {
			const m = e instanceof Error ? e.message : String(e);
			if (needsPassphrase(m)) {
				setError("This key file is protected by a passphrase: type it below.");
				pass.current?.focus();
			} else setError(inPlainWords(m, machine.name));
		} finally {
			setBusy(false);
		}
	};
	if (stored?.ssh)
		return (
			<div class="panel">
				<h3 class="panel-title">
					<Icon.check size={16} />
					Stored {stored.ssh.label}
				</h3>
				<div class="field">
					<span class="label">
						<Icon.sshKey size={14} />
						Public key
					</span>
					<span class="ssh-public">
						<code class="mono">{stored.ssh.public}</code>
						<CopyId text={stored.ssh.public} label="Copy the public key" said="Copied the public key: add it to authorized_keys on the host" />
					</span>
				</div>
				<p class="hint">
					Add it to <code>~/.ssh/authorized_keys</code> on {stored.ssh.hosts.length ? stored.ssh.hosts.join(", ") : "each host"}. Agents get the key only when you give it to them; then <code>ssh user@host</code> in their sandbox logs in.
				</p>
				<div class="cred-form-actions">
					<Button class="btn-primary btn-solid" type="button" onClick={onDone} icon={Icon.check}>
						Done
					</Button>
				</div>
			</div>
		);
	return (
		<div
			class="panel"
			onKeyDown={(e) => {
				if (e.key === "Enter" && e.target instanceof HTMLInputElement) {
					e.preventDefault();
					void store();
				}
			}}
		>
			<h3 class="panel-title">
				<Icon.plus size={16} />
				Add an SSH key
			</h3>
			{error && (
				<p class="error-text section-error" role="alert">
					{error}
				</p>
			)}
			<Segmented
				label="How to add the key"
				value={mode}
				onChange={(v) => (setMode(v), setError(null))}
				options={[
					{ value: "generate", label: "Generate", icon: <Icon.sparkles size={14} /> },
					{ value: "import", label: "Import", icon: <Icon.file size={14} /> },
				]}
			/>
			<div class="field-pair">
				<div class="field">
					<label for="ssh-label">
						<Icon.tag size={14} />
						Label
					</label>
					<input id="ssh-label" class="input" value={label} onInput={(e) => setLabel(e.currentTarget.value)} placeholder="Lab server" />
				</div>
				<div class="field">
					<label for="ssh-hosts">
						<Icon.globe size={14} />
						Hosts it may log in to
					</label>
					<input id="ssh-hosts" class="input mono" value={hosts} onInput={(e) => setHosts(e.currentTarget.value)} placeholder="lab.example.com, 10.0.0.0/24" {...plain} />
				</div>
			</div>
			{mode === "import" && (
				<>
					<div class="field">
						<label for="ssh-private">
							<Icon.lock size={14} />
							Private key
						</label>
						<textarea id="ssh-private" class="textarea mono kube-config" rows={6} value={privateKey} onInput={(e) => setPrivateKey(e.currentTarget.value)} placeholder="-----BEGIN OPENSSH PRIVATE KEY-----" {...plain} />
						<div>
							<input
								ref={file}
								type="file"
								class="visually-hidden"
								tabIndex={-1}
								aria-hidden="true"
								onChange={async (e) => {
									const f = e.currentTarget.files?.[0];
									if (f) setPrivateKey(await f.text());
									e.currentTarget.value = "";
								}}
							/>
							<Button type="button" class="btn-quiet" icon={Icon.folder} onClick={() => file.current?.click()}>
								Choose file
							</Button>
						</div>
					</div>
					<div class="field">
						<label for="ssh-passphrase">
							<Icon.lock size={14} />
							Passphrase
						</label>
						<input id="ssh-passphrase" ref={pass} class="input" type="password" value={passphrase} onInput={(e) => setPassphrase(e.currentTarget.value)} placeholder="Only if the key file has one" autoComplete="off" />
					</div>
				</>
			)}
			<div class="cred-form-actions">
				<Button class="btn-primary btn-solid" type="button" disabled={busy} busy={busy} onClick={() => void store()} icon={Icon.save}>
					{mode === "generate" ? "Generate" : "Import"}
				</Button>
				<Button class="btn-quiet" type="button" onClick={onDone} icon={Icon.close}>
					Cancel
				</Button>
			</div>
			<p class="hint">
				The private key is kept sealed by dine and never enters a sandbox: {machine.name} makes the SSH login itself, only to the hosts listed. {mode === "generate" ? "A new Ed25519 key is made; copy its public key next." : "Import an OpenSSH key file (id_ed25519, id_rsa); it is opened once and never sent back."}
			</p>
		</div>
	);
}
