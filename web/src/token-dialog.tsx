// Adding a token for a service whose tokens are made with chosen permissions
// (Cloudflare): which token to make there, then its label, tags and the
// token itself. The token is read from its field once, sent to the machine,
// and the field is emptied; this page never keeps or logs it.

import { useState } from "preact/hooks";
import type { Dine } from "./dine";
import { Dialog } from "./dialog";
import { connectRequest, permissionGroups, tokenTemplate } from "./cloudflare-view";
import { tokenBlockReason } from "./connectors-view";
import { inPlainWords } from "./machine-error";
import type { MachineInfo, TokenProvider } from "./types";
import { Button, ButtonLink, Icon, toast } from "./ui";

export function TokenDialog({ dine, machine, p, onClose, onDone }: { dine: Dine; machine: MachineInfo; p: TokenProvider; onClose: () => void; onDone: () => Promise<void> }) {
	const [label, setLabel] = useState("");
	const [tags, setTags] = useState("");
	const [token, setToken] = useState("");
	const [sure, setSure] = useState(false);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const scope = p.scopes.find((s) => s.id === p.default_scope);
	const why = tokenBlockReason(p, token, p.default_scope, sure);
	const id = `token-dialog-${p.id}`;
	const save = async () => {
		const req = connectRequest(p, { token, label, tags });
		// Taken once: whatever the machine answers, the field does not keep it.
		setToken("");
		setBusy(true);
		setError(null);
		try {
			const r = await dine.request(machine, req);
			if (r.result === "error") throw new Error(r.message);
			if (r.result === "connected") toast(`Connected ${r.credential.connection?.label ?? r.credential.name}`);
			await onDone();
		} catch (e) {
			setError(`${inPlainWords(e instanceof Error ? e.message : String(e), machine.name)} Paste the token again to retry.`);
		} finally {
			setBusy(false);
		}
	};
	return (
		<Dialog titleId={`${id}-title`} leadId={`${id}-lead`} class="token-dialog" onClose={onClose}>
			<h2 id={`${id}-title`}>Add a {p.name} token</h2>
			<p id={`${id}-lead`} class="lead">
				{p.token_help}
			</p>
			{p.token_page && (
				<ButtonLink class="btn-quiet" href={tokenTemplate(p) ?? p.token_page} icon={Icon.open}>
					{tokenTemplate(p) ? `Make the token in ${p.name}, filled in` : `Open ${p.name} API Tokens`}
				</ButtonLink>
			)}
			{p.permissions?.length ? (
				<div class="token-perms" aria-label="Permissions to add">
					{permissionGroups(p.permissions).map((g) => (
						<section key={g.group}>
							<h3>{g.group}</h3>
							<ul>
								{g.items.map((x) => (
									<li key={x.name}>
										<strong>{x.name}</strong>
										<span class={`badge ${x.access === "Read" ? "cred-ro" : "conn-default"}`}>{x.access}</span>
										{x.optional && <em class="token-optional">optional</em>}
										<small>{x.why}</small>
									</li>
								))}
							</ul>
						</section>
					))}
				</div>
			) : null}
			<form
				class="conn-client-form"
				onSubmit={(e) => {
					e.preventDefault();
					if (!why && !busy) void save();
				}}
			>
				<div class="field">
					<label for={`${id}-label`}>Label (optional)</label>
					<input id={`${id}-label`} class="input" autoComplete="off" maxLength={80} value={label} onInput={(e) => setLabel(e.currentTarget.value)} placeholder="Deploys" />
				</div>
				<div class="field">
					<label for={`${id}-tags`}>Tags (optional)</label>
					<input id={`${id}-tags`} class="input" autoComplete="off" autoCapitalize="off" spellcheck={false} value={tags} onInput={(e) => setTags(e.currentTarget.value)} placeholder="work, dns" />
				</div>
				<div class="field">
					<label for={`${id}-token`}>{p.name} token</label>
					<input id={`${id}-token`} class="input mono" type="password" autoComplete="new-password" autoCapitalize="off" spellcheck={false} value={token} onInput={(e) => setToken(e.currentTarget.value)} />
				</div>
				{scope && !scope.read_only && (
					<div class="conn-warn">
						<p>
							<Icon.alert size={16} />
							<strong>This lets agents change your {p.name} setup, as far as the token's permissions allow.</strong>
						</p>
						<label class="conn-sure">
							<input type="checkbox" checked={sure} onChange={(e) => setSure(e.currentTarget.checked)} />
							<span>I understand agents given this connection can change my {p.name} data</span>
						</label>
					</div>
				)}
				<p class="hint">
					dine checks the token with {p.name} before keeping it, and keeps the accounts and zones it reaches and its end date. Sandboxes only ever see a placeholder, sent as the {p.header} header to {p.hosts.join(", ")} only.
				</p>
				{error && (
					<p class="error-text" role="alert">
						{error}
					</p>
				)}
				<div class="bulk-dialog-foot">
					<Button class="btn-quiet" onClick={onClose} icon={Icon.close}>
						Cancel
					</Button>
					<Button type="submit" class="btn-primary" icon={Icon.save} busy={busy} why={why ?? undefined}>
						Connect
					</Button>
				</div>
			</form>
		</Dialog>
	);
}
