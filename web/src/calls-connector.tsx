// Settings > Connectors > Phone calls: the machine's Vapi API key, which
// places the calls agents ask for with `dine call` once the owner approves
// each one. The key is pasted once and sealed on the machine; it is never
// shown again, never sent to a browser, and no sandbox holds it, not even a
// placeholder, so no agent can dial on its own.

import { useState } from "preact/hooks";
import type { Dine } from "./dine";
import { ConfirmButton } from "./confirm";
import { Link } from "./link";
import { ServiceLogo } from "./logos/logo";
import { SettingsCard, Status } from "./settings-row";
import { useCalls } from "./calls-store";
import type { MachineInfo } from "./types";
import { Button, Icon, toast } from "./ui";

const VAPI_KEYS = "https://dashboard.vapi.ai/org/api-keys";

export function CallsConnector({ dine, machine }: { dine: Dine; machine: MachineInfo }) {
	const { data, store } = useCalls(dine);
	const s = data.settings.get(machine.id);
	const [key, setKey] = useState("");
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const connect = async () => {
		setBusy(true);
		setError(null);
		try {
			await store.connect(machine.id, key.trim());
			setKey("");
			toast(`Phone calls are set up on ${machine.name}`);
		} catch (e) {
			setError(e instanceof Error ? e.message : String(e));
		} finally {
			setBusy(false);
		}
	};
	const disconnect = () =>
		store.disconnect(machine.id).then(
			() => toast(`Disconnected Vapi on ${machine.name}. Delete the key in Vapi too.`),
			(e) => toast(e instanceof Error ? e.message : String(e), "bad"),
		);
	return (
		<SettingsCard
			mark={<ServiceLogo kind="vapi" />}
			title="Phone calls (Vapi)"
			summary={s?.connected ? `Calls go out from ${(s.numbers ?? []).join(", ") || "the account's number"}` : "An AI voice calls businesses for your agents, after you approve each call"}
			status={!s ? <Status tone="off">Not loaded</Status> : s.connected ? <Status tone="ok">Connected</Status> : <Status tone="off">Not connected</Status>}
			remember={{ page: "connectors", group: "calls" }}
		>
			<div class="scard-pad">
				<p class="hint">
					Agents ask with <code>dine call</code>; nothing dials until you approve the call in <Link to={{ name: "calls" }}>Calls</Link>. The voice says it is an AI assistant calling on your behalf, never gives payment details, and hangs up at your time limit. Setup, costs and recording rules: docs/calls.md.
				</p>
				{s?.connected ? (
					s.editable && <ConfirmButton class="btn-quiet" label="Disconnect Vapi" title="Forgets the key on this machine; delete it in Vapi too" confirm="Disconnect?" icon={Icon.trash} onConfirm={() => void disconnect()} />
				) : s?.editable === false ? (
					<p class="hint">Only the owner connects Vapi.</p>
				) : (
					<form
						class="panel conn-picker"
						onSubmit={(e) => {
							e.preventDefault();
							if (key.trim()) void connect();
						}}
					>
						<p class="hint">
							In Vapi's dashboard, open{" "}
							<a href={VAPI_KEYS} target="_blank" rel="noopener noreferrer">
								API Keys
							</a>{" "}
							and copy the <strong>private</strong> key. The account needs a phone number that can call out (imported from Twilio); dine checks it has one before keeping the key.
						</p>
						<div class="field">
							<label for={`vapi-key-${machine.id}`}>Vapi private API key</label>
							<input id={`vapi-key-${machine.id}`} class="input mono" type="password" autoComplete="new-password" autoCapitalize="off" spellcheck={false} value={key} onInput={(e) => setKey(e.currentTarget.value)} />
						</div>
						<p class="hint">{machine.name} keeps the key sealed and uses it only to place calls you approved. This page does not keep it, and no sandbox ever sees it.</p>
						{error && (
							<p class="error-text" role="alert">
								{error}
							</p>
						)}
						<div class="panel-actions">
							<Button type="submit" class="btn-primary" icon={Icon.save} busy={busy} why={key.trim() ? undefined : "Paste the key"}>
								Save
							</Button>
						</div>
					</form>
				)}
			</div>
		</SettingsCard>
	);
}
