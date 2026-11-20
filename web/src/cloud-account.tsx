// AWS, Google Cloud and Azure accounts on the Credentials page: one row per
// account (which account, what agents may do with it), and the panels that
// add one. The secret goes to the machine once; it is never shown or sent back.

import { useRef, useState } from "preact/hooks";
import { ago } from "./changes-view";
import { CLOUD_NAME, CLOUD_SEES, CLOUD_UNSUPPORTED, awsAddRequest, azureAddRequest, cloudAccount, cloudLimits, gcpAddRequest, gcpKey, masked } from "./cloud-view";
import { ConfirmButton } from "./confirm";
import { useCredEdit } from "./cred-edit";
import type { Dine } from "./dine";
import { inPlainWords } from "./machine-error";
import { Detail, SettingsRow } from "./settings-row";
import type { CloudSpec, CredInfo, MachineInfo, Request } from "./types";
import { Button, CredIcon, Icon, toast } from "./ui";

const none = (l: string[], what: string) => (l.length ? <code class="mono">{l.join(", ")}</code> : what);

/** Every readable field of an account, by provider. */
function Fields({ s }: { s: CloudSpec }) {
	if (s.provider === "aws")
		return (
			<>
				<Detail name="Access key id">
					<code class="mono">{masked(s.access_key_id)}</code>
				</Detail>
				<Detail name="Assumes role">{s.role_arn ? <code class="mono">{s.role_arn}</code> : "None: requests are signed with the access key itself"}</Detail>
				{s.external_id && (
					<Detail name="External id">
						<code class="mono">{s.external_id}</code>
					</Detail>
				)}
				{s.session_policy && (
					<Detail name="Session policy">
						<code class="mono cloud-policy">{s.session_policy}</code>
					</Detail>
				)}
				<Detail name="Services">{none(s.services, "Any service")}</Detail>
				<Detail name="Regions">{none(s.regions, "Any region")}</Detail>
			</>
		);
	if (s.provider === "gcp")
		return (
			<>
				<Detail name="Project">
					<code class="mono">{s.project_id}</code>
				</Detail>
				<Detail name="Service account">
					<code class="mono">{s.client_email}</code>
				</Detail>
				<Detail name="Scopes">{none(s.scopes, "cloud-platform")}</Detail>
			</>
		);
	return (
		<>
			<Detail name="Tenant">
				<code class="mono">{s.tenant_id}</code>
			</Detail>
			<Detail name="Client">
				<code class="mono">{masked(s.client_id)}</code>
			</Detail>
			<Detail name="Subscription">{s.subscription_id ? <code class="mono">{s.subscription_id}</code> : "None given"}</Detail>
			<Detail name="Tokens for">{none(s.resources, "Azure Resource Manager only")}</Detail>
		</>
	);
}

/** One cloud account: which account and what it allows; every field in its details. */
export function CloudRow({ c, s, busy, toggle, onRemove }: { c: CredInfo; s: CloudSpec; busy: boolean; toggle: preact.ComponentChildren; onRemove: () => void }) {
	const e = useCredEdit(c, c.name);
	return (
		<SettingsRow
			mark={<CredIcon c={c} />}
			title={e.title}
			badges={e.tags}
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
					<Fields s={s} />
					<Detail name="Sandboxes see">{CLOUD_SEES[s.provider]}</Detail>
					<Detail name="Not supported">{CLOUD_UNSUPPORTED[s.provider]}</Detail>
					{c.added ? <Detail name="Stored">{ago(c.added)}</Detail> : null}
				</dl>
			}
		>
			{e.sub && <span class="row-sub">{e.sub}</span>}
			<span class="row-sub">
				{cloudAccount(s)} · {cloudLimits(s)}
			</span>
		</SettingsRow>
	);
}

const plain = { autoCapitalize: "off", autoCorrect: "off", spellcheck: false } as const;

/** A labelled input of an Add panel. */
function Field({ id, label, icon: I, value, set, placeholder, secret, mono = true }: { id: string; label: string; icon: (p: { size?: number }) => preact.JSX.Element; value: string; set: (v: string) => void; placeholder?: string; secret?: boolean; mono?: boolean }) {
	return (
		<div class="field">
			<label for={id}>
				<I size={14} />
				{label}
			</label>
			<input id={id} class={mono && !secret ? "input mono" : "input"} type={secret ? "password" : "text"} autoComplete="off" value={value} onInput={(e) => set(e.currentTarget.value)} placeholder={placeholder} {...plain} />
		</div>
	);
}

/** An Add panel: its fields, Store and Cancel, and the least-privilege hint. Sends `build()`'s request once; `clear` empties the secret after. */
function AddPanel({ dine, machine, provider, title, build, clear, onStored, onCancel, hint, children }: { dine: Dine; machine: MachineInfo; provider: CloudSpec["provider"]; title: string; build: () => { request?: Extract<Request, { op: "cloud_add" }>; problem?: string }; clear: () => void; onStored: () => unknown; onCancel: () => void; hint: preact.ComponentChildren; children: preact.ComponentChildren }) {
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const store = async () => {
		const { request, problem } = build();
		if (!request) return setError(problem ?? null);
		setBusy(true);
		try {
			const r = await dine.request(machine, request);
			if (r.result === "error") throw new Error(r.message);
			const c = r.result === "credentials" ? r.credentials[0] : undefined;
			toast(`Stored ${c?.name ?? `the ${CLOUD_NAME[provider]} account`} on ${machine.name}`);
			// The secret leaves the page once stored.
			clear();
			setError(null);
			await onStored();
		} catch (e) {
			setError(inPlainWords(e instanceof Error ? e.message : String(e), machine.name));
		} finally {
			setBusy(false);
		}
	};
	return (
		<div class="panel">
			<h3 class="panel-title">
				<Icon.plus size={16} />
				{title}
			</h3>
			{error && (
				<p class="error-text section-error" role="alert">
					{error}
				</p>
			)}
			{children}
			<div class="cred-form-actions">
				<Button class="btn-primary btn-solid" type="button" disabled={busy} busy={busy} onClick={() => void store()} icon={Icon.save}>
					Store
				</Button>
				<Button class="btn-quiet" type="button" onClick={onCancel} icon={Icon.close}>
					Cancel
				</Button>
			</div>
			<p class="hint">{hint}</p>
		</div>
	);
}

type AddProps = { dine: Dine; machine: MachineInfo; onStored: () => unknown; onCancel: () => void };

/** Adds an AWS access key, optionally assuming a role narrowed by a session policy. */
export function AddAws(p: AddProps) {
	const [f, setF] = useState({ name: "", accessKeyId: "", secret: "", roleArn: "", externalId: "", sessionPolicy: "", services: "", regions: "" });
	const set = (k: keyof typeof f) => (v: string) => setF((x) => ({ ...x, [k]: v }));
	return (
		<AddPanel
			{...p}
			provider="aws"
			title="Add an AWS account"
			build={() => awsAddRequest(f)}
			clear={() => setF((x) => ({ ...x, secret: "" }))}
			hint={
				<>
					Give agents the least the work needs: a role with only the actions they use, assumed with a session policy narrowing it further, not an admin key. The secret stays on {p.machine.name}; sandboxes get placeholders and dine signs their requests. Leave services and regions empty to allow any.
				</>
			}
		>
			<div class="field-pair">
				<Field id="aws-key-id" label="Access key id" icon={Icon.key} value={f.accessKeyId} set={set("accessKeyId")} placeholder="AKIA..." />
				<Field id="aws-secret" label="Secret access key" icon={Icon.lock} value={f.secret} set={set("secret")} placeholder="Paste the secret" secret />
			</div>
			<div class="field-pair">
				<Field id="aws-role" label="Role to assume" icon={Icon.person} value={f.roleArn} set={set("roleArn")} placeholder="arn:aws:iam::123456789012:role/agents" />
				<Field id="aws-external-id" label="External id" icon={Icon.hash} value={f.externalId} set={set("externalId")} placeholder="None" />
			</div>
			<div class="field">
				<label for="aws-policy">
					<Icon.file size={14} />
					Session policy
				</label>
				<textarea id="aws-policy" class="textarea mono cloud-policy-input" rows={4} value={f.sessionPolicy} onInput={(e) => set("sessionPolicy")(e.currentTarget.value)} placeholder='{"Version":"2012-10-17","Statement":[...]}' {...plain} />
			</div>
			<div class="field-pair">
				<Field id="aws-services" label="Services agents may call" icon={Icon.box} value={f.services} set={set("services")} placeholder="Any service (s3, ec2, ...)" />
				<Field id="aws-regions" label="Regions" icon={Icon.globe} value={f.regions} set={set("regions")} placeholder="Any region (eu-west-1, ...)" />
			</div>
			<Field id="aws-name" label="Name" icon={Icon.tag} value={f.name} set={set("name")} placeholder="aws-<account>" />
		</AddPanel>
	);
}

/** Adds a Google Cloud service account from its JSON key, chosen or pasted, read here to show which it is before it is stored. */
export function AddGcp(p: AddProps) {
	const [key, setKey] = useState("");
	const [name, setName] = useState("");
	const file = useRef<HTMLInputElement>(null);
	const k = key.trim() ? gcpKey(key) : null;
	return (
		<AddPanel
			{...p}
			provider="gcp"
			title="Add a Google Cloud service account"
			build={() => gcpAddRequest({ name, key })}
			clear={() => setKey("")}
			hint={
				<>
					Give agents the least the work needs: a service account of their own with narrow roles on one project, not your own sign-in or an owner. The key stays on {p.machine.name}; sandboxes get placeholders and dine mints short-lived tokens for them.
				</>
			}
		>
			<div class="field">
				<label for="gcp-key">
					<Icon.file size={14} />
					Service account key (JSON)
				</label>
				<textarea id="gcp-key" class="textarea mono kube-config" rows={6} value={key} onInput={(e) => setKey(e.currentTarget.value)} placeholder="Paste the key file, or choose it" {...plain} />
				<div>
					<input
						ref={file}
						type="file"
						accept="application/json,.json"
						class="visually-hidden"
						tabIndex={-1}
						aria-hidden="true"
						onChange={async (e) => {
							const f = e.currentTarget.files?.[0];
							if (f) setKey(await f.text());
							e.currentTarget.value = "";
						}}
					/>
					<Button type="button" class="btn-quiet" icon={Icon.folder} onClick={() => file.current?.click()}>
						Choose file
					</Button>
				</div>
				{k?.problem !== undefined && k && (
					<span class="field-error" role="alert">
						{k.problem}
					</span>
				)}
			</div>
			{k && k.problem === undefined && (
				<dl class="srow-dl">
					<Detail name="Project">
						<code class="mono">{k.project_id}</code>
					</Detail>
					<Detail name="Service account">
						<code class="mono">{k.client_email}</code>
					</Detail>
				</dl>
			)}
			<Field id="gcp-name" label="Name" icon={Icon.tag} value={name} set={setName} placeholder="gcp-<project>" />
		</AddPanel>
	);
}

/** Adds an Azure service principal and its client secret. */
export function AddAzure(p: AddProps) {
	const [f, setF] = useState({ name: "", tenantId: "", clientId: "", secret: "", subscriptionId: "", resources: "" });
	const set = (k: keyof typeof f) => (v: string) => setF((x) => ({ ...x, [k]: v }));
	return (
		<AddPanel
			{...p}
			provider="azure"
			title="Add an Azure service principal"
			build={() => azureAddRequest(f)}
			clear={() => setF((x) => ({ ...x, secret: "" }))}
			hint={
				<>
					Give agents the least the work needs: a service principal with a role assignment scoped to one resource group or resource, not Owner or Contributor on the subscription. The secret stays on {p.machine.name}; sandboxes get placeholders and dine mints short-lived tokens for them.
				</>
			}
		>
			<div class="field-pair">
				<Field id="az-tenant" label="Tenant id" icon={Icon.users} value={f.tenantId} set={set("tenantId")} placeholder="00000000-0000-0000-0000-000000000000" />
				<Field id="az-client" label="Client id" icon={Icon.person} value={f.clientId} set={set("clientId")} placeholder="00000000-0000-0000-0000-000000000000" />
			</div>
			<div class="field-pair">
				<Field id="az-secret" label="Client secret" icon={Icon.lock} value={f.secret} set={set("secret")} placeholder="Paste the secret" secret />
				<Field id="az-subscription" label="Subscription id" icon={Icon.hash} value={f.subscriptionId} set={set("subscriptionId")} placeholder="None" />
			</div>
			<div class="field-pair">
				<Field id="az-resources" label="Resources agents may get tokens for" icon={Icon.globe} value={f.resources} set={set("resources")} placeholder="Azure Resource Manager only" />
				<Field id="az-name" label="Name" icon={Icon.tag} value={f.name} set={set("name")} placeholder="azure-<subscription>" />
			</div>
		</AddPanel>
	);
}
