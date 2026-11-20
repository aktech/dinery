// Kubernetes clusters on the Credentials page: one row per cluster (its
// server, limits and how the machine logs in), and the panel that adds one
// from a kubeconfig. The kubeconfig goes to the machine once; its token or
// client key is never shown or sent back.

import { useRef, useState } from "preact/hooks";
import { ago } from "./changes-view";
import { ConfirmButton } from "./confirm";
import { useCredEdit } from "./cred-edit";
import type { Dine } from "./dine";
import { kubeAddRequest, kubeHost, kubeNamespaces, parseNamespaces } from "./kube-view";
import { inPlainWords } from "./machine-error";
import { Detail, SettingsRow } from "./settings-row";
import type { CredInfo, KubeInfo, MachineInfo } from "./types";
import { Button, CredIcon, Icon, toast } from "./ui";

/** One cluster: the server and its limits, with the limits changeable in its details. */
export function KubeRow({ c, k, busy, toggle, onLimits, onRemove }: { c: CredInfo; k: KubeInfo; busy: boolean; toggle: preact.ComponentChildren; onLimits: (namespaces: string[], readOnly: boolean) => Promise<boolean>; onRemove: () => void }) {
	const e = useCredEdit(c, c.name);
	return (
		<SettingsRow
			mark={<CredIcon c={c} />}
			title={e.title}
			badges={
				<>
					{k.read_only ? <span class="badge cred-ro">Read-only</span> : <span class="badge cred-bad">Can change</span>}
					{e.tags}
				</>
			}
			toggle={toggle}
			pencil={e.pencil}
			editor={e.editor}
			actions={
				<ConfirmButton class="btn-quiet" disabled={busy} label={`Remove ${c.name}`} confirm="Remove?" onConfirm={onRemove} icon={Icon.trash}>
					Remove
				</ConfirmButton>
			}
			details={
				<dl class="srow-dl">
					<Detail name="Server">
						<code class="mono">{k.server}</code>
					</Detail>
					<Detail name="Context">{k.context}</Detail>
					<Detail name="Logs in with">A {k.auth}, kept on this machine</Detail>
					{k.namespace && <Detail name="Default namespace">{k.namespace}</Detail>}
					<Detail name="Namespaces">
						<LimitsField k={k} busy={busy} onSave={onLimits} />
					</Detail>
					<Detail name="Sandboxes see">
						<code class="mono">~/.kube/config</code>, pointing at this machine with a placeholder token
					</Detail>
					<Detail name="Never through dine">Reading Secrets, service account tokens, certificate requests, impersonation</Detail>
					{c.added ? <Detail name="Stored">{ago(c.added)}</Detail> : null}
				</dl>
			}
		>
			{e.sub && <span class="row-sub">{e.sub}</span>}
			<span class="row-sub">
				{kubeHost(k.server)} · {kubeNamespaces(k)}
			</span>
		</SettingsRow>
	);
}

function LimitsField({ k, busy, onSave }: { k: KubeInfo; busy: boolean; onSave: (namespaces: string[], readOnly: boolean) => Promise<boolean> }) {
	const [text, setText] = useState(k.namespaces.join(", "));
	const [readOnly, setReadOnly] = useState(k.read_only);
	const parsed = parseNamespaces(text);
	const changed = parsed.namespaces.join(",") !== k.namespaces.join(",") || readOnly !== k.read_only;
	return (
		<span class="kube-limits">
			<input class="input mono" aria-label="Namespaces agents may use" placeholder="Every namespace" value={text} onInput={(e) => setText(e.currentTarget.value)} autoCapitalize="off" spellcheck={false} aria-invalid={parsed.problem ? true : undefined} />
			<label class="toggle">
				<input type="checkbox" checked={readOnly} onChange={(e) => setReadOnly(e.currentTarget.checked)} />
				Read-only
			</label>
			<Button type="button" class="btn-quiet" disabled={busy || !changed || !!parsed.problem} onClick={() => void onSave(parsed.namespaces, readOnly)}>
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

/** Adds one context of a kubeconfig, pasted or read from a file in the browser. */
export function AddKube({ dine, machine, onStored, onCancel }: { dine: Dine; machine: MachineInfo; onStored: () => unknown; onCancel: () => void }) {
	const [kubeconfig, setKubeconfig] = useState("");
	const [context, setContext] = useState("");
	const [name, setName] = useState("");
	const [namespaces, setNamespaces] = useState("");
	const [readOnly, setReadOnly] = useState(true);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const file = useRef<HTMLInputElement>(null);
	const store = async () => {
		const { request, problem } = kubeAddRequest({ kubeconfig, context, name, namespaces, readOnly });
		if (!request) return setError(problem ?? null);
		setBusy(true);
		try {
			const r = await dine.request(machine, request);
			if (r.result === "error") throw new Error(r.message);
			const c = r.result === "credentials" ? r.credentials[0] : undefined;
			toast(`Stored ${c?.name ?? "the cluster"} on ${machine.name}`);
			// The kubeconfig leaves the page once stored.
			setKubeconfig("");
			await onStored();
		} catch (e) {
			setError(inPlainWords(e instanceof Error ? e.message : String(e), machine.name));
		} finally {
			setBusy(false);
		}
	};
	const plain = { autoCapitalize: "off", autoCorrect: "off", spellcheck: false } as const;
	return (
		<div class="panel">
			<h3 class="panel-title">
				<Icon.plus size={16} />
				Add a Kubernetes cluster
			</h3>
			{error && (
				<p class="error-text section-error" role="alert">
					{error}
				</p>
			)}
			<div class="field">
				<label for="kube-config">
					<Icon.file size={14} />
					Kubeconfig
				</label>
				<textarea id="kube-config" class="textarea mono kube-config" rows={6} value={kubeconfig} onInput={(e) => setKubeconfig(e.currentTarget.value)} placeholder="Paste the output of kubectl config view --minify --flatten" {...plain} />
				<div>
					<input
						ref={file}
						type="file"
						class="visually-hidden"
						tabIndex={-1}
						aria-hidden="true"
						onChange={async (e) => {
							const f = e.currentTarget.files?.[0];
							if (f) setKubeconfig(await f.text());
							e.currentTarget.value = "";
						}}
					/>
					<Button type="button" class="btn-quiet" icon={Icon.folder} onClick={() => file.current?.click()}>
						Choose file
					</Button>
				</div>
			</div>
			<div class="field-pair">
				<div class="field">
					<label for="kube-context">
						<Icon.layers size={14} />
						Context
					</label>
					<input id="kube-context" class="input mono" value={context} onInput={(e) => setContext(e.currentTarget.value)} placeholder="The kubeconfig's current context" {...plain} />
				</div>
				<div class="field">
					<label for="kube-name">
						<Icon.tag size={14} />
						Name
					</label>
					<input id="kube-name" class="input mono" value={name} onInput={(e) => setName(e.currentTarget.value)} placeholder="kube-<context>" {...plain} />
				</div>
			</div>
			<div class="field-pair">
				<div class="field">
					<label for="kube-namespaces">
						<Icon.box size={14} />
						Namespaces agents may use
					</label>
					<input id="kube-namespaces" class="input mono" value={namespaces} onInput={(e) => setNamespaces(e.currentTarget.value)} placeholder="Every namespace" {...plain} />
				</div>
				<div class="field">
					<span class="label">
						<Icon.lock size={14} />
						Access
					</span>
					<div class="kube-ro">
						<label class="toggle">
							<input type="checkbox" checked={readOnly} onChange={(e) => setReadOnly(e.currentTarget.checked)} />
							Read-only: get, list and watch
						</label>
					</div>
				</div>
			</div>
			<div class="cred-form-actions">
				<Button class="btn-primary btn-solid" type="button" disabled={busy} busy={busy} onClick={() => void store()} icon={Icon.save}>
					Store
				</Button>
				<Button class="btn-quiet" type="button" onClick={onCancel} icon={Icon.close}>
					Cancel
				</Button>
			</div>
			<p class="hint">
				Give agents the least the work needs: a service account with a Role and RoleBinding in only the namespaces they use, not your admin context. The token or client key stays on {machine.name}; sandboxes get a kubeconfig pointing at it with a placeholder, and every request they make is in their audit log. Files the kubeconfig names are not read here: use <code>dine kube add</code> on the machine that has them.
			</p>
		</div>
	);
}
