// Settings, Notifications: what the signed-in person hears about on which
// channel, where their email goes, this device's push, and (for an owner)
// the mail server that sends the fleet's email. The choices live in the
// fleet-wide profile, so any machine answers; the SMTP password is kept on
// the machine that sends and never in this browser.

import { useEffect, useState } from "preact/hooks";
import type { Dine, MachineState } from "./dine";
import { Fold } from "./fold";
import { goTo } from "./link";
import { inPlainWords } from "./machine-error";
import { Segmented, ToggleGroup } from "./segmented";
import type { Channel, EventKind, NotifyPrefs, NotifySettings, Response, Smtp } from "./types";
import { Button, Icon, OsMark, toast } from "./ui";
import "./notifications.css";

const CHANNELS: [Channel, string][] = [
	["email", "Email"],
	["in_app", "In app"],
	["push", "Push"],
];

const CHANNEL_WORD: Record<Channel, string> = { email: "emails", in_app: "the bell in the app", push: "push notifications" };

/** The prefs that give each kind exactly the channels `s` shows, with one switched. */
export function prefsWith(s: NotifySettings, kind: EventKind | null, channel: Channel, on: boolean): NotifyPrefs {
	const events: Partial<Record<EventKind, Channel[]>> = {};
	for (const e of s.events) {
		const set = new Set(e.channels);
		if (e.kind === kind) on ? set.add(channel) : set.delete(channel);
		events[e.kind] = CHANNELS.map(([c]) => c).filter((c) => set.has(c));
	}
	return { address: s.address_editable ? s.address : null, events };
}

function reply(r: Response): NotifySettings {
	if (r.result === "notify") return r.settings;
	throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
}

export function Notifications({ dine, off, channel }: { dine: Dine; off?: EventKind; channel?: Channel }) {
	const machines = [...dine.states.values()];
	const online = machines.find((s) => s.link === "online");
	const [settings, setSettings] = useState<NotifySettings | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	const name = online?.machine.name ?? "the machine";

	useEffect(() => {
		if (!online) return;
		dine.request(online.machine, { op: "notify_get" }).then(
			(r) => {
				try {
					setSettings(reply(r));
					setError(null);
				} catch (e) {
					setError(inPlainWords(e instanceof Error ? e.message : String(e), name));
				}
			},
			(e) => setError(String(e)),
		);
	}, [online?.machine.id]);

	const save = async (prefs: NotifyPrefs, said?: string) => {
		if (!online) return false;
		setBusy(true);
		try {
			setSettings(reply(await dine.request(online.machine, { op: "notify_set", prefs })));
			setError(null);
			if (said) toast(said);
			return true;
		} catch (e) {
			setError(inPlainWords(e instanceof Error ? e.message : String(e), name));
			return false;
		} finally {
			setBusy(false);
		}
	};

	if (!online) return <p class="hint">No machine is online. Notification settings open here once one answers.</p>;
	return (
		<>
			{error && (
				<p class="error-text section-error" role="alert">
					{error}
				</p>
			)}
			{!settings && !error && <p class="hint">Reading your settings from {name}…</p>}
			{settings && off && <TurnOff settings={settings} kind={off} channel={channel ?? "email"} busy={busy} save={save} />}
			{settings && <Events settings={settings} busy={busy} save={save} />}
			{settings && <Where dine={dine} settings={settings} busy={busy} save={save} />}
			{settings?.smtp_editable && <MailServer dine={dine} machines={machines} settings={settings} onSaved={setSettings} />}
		</>
	);
}

type Save = (prefs: NotifyPrefs, said?: string) => Promise<boolean>;

/** Asked from a turn-off link in an email: one press turns that kind off. */
function TurnOff({ settings, kind, channel, busy, save }: { settings: NotifySettings; kind: EventKind; channel: Channel; busy: boolean; save: Save }) {
	const e = settings.events.find((x) => x.kind === kind);
	const leave = () => goTo({ name: "config", section: "notifications" });
	if (!e) return null;
	const on = e.channels.includes(channel);
	return (
		<div class="panel notify-off" role="status">
			<h3 class="panel-title">
				<Icon.bell size={16} />
				{on ? `Turn off ${CHANNEL_WORD[channel]} for "${e.label}"?` : `${e.label}: ${CHANNEL_WORD[channel]} are off`}
			</h3>
			<div class="panel-actions notify-actions">
				{on && (
					<Button class="btn-primary" busy={busy} icon={Icon.check} onClick={async () => (await save(prefsWith(settings, kind, channel, false), `Turned off ${CHANNEL_WORD[channel]} for "${e.label}"`)) && leave()}>
						Turn off
					</Button>
				)}
				<Button class="btn-quiet" onClick={leave}>
					{on ? "Keep" : "Done"}
				</Button>
			</div>
		</div>
	);
}

/** The kinds in `list`, each with a toggle per channel. Every press saves. */
function Kinds({ settings, list, busy, save }: { settings: NotifySettings; list: NotifySettings["events"]; busy: boolean; save: Save }) {
	return (
		<ul class="rows notify-events">
			{list.map((e) => (
				<li class="row notify-event" key={e.kind}>
					<span class="notify-label">{e.label}</span>
					<ToggleGroup
						label={e.label}
						class="notify-channels"
						values={e.channels}
						disabled={busy}
						options={CHANNELS.map(([c, word]) => ({ value: c, name: `${word} for ${e.label}`, icon: e.channels.includes(c) ? <Icon.check size={15} /> : undefined, label: word }))}
						onToggle={(c) => void save(prefsWith(settings, e.kind, c, !e.channels.includes(c)))}
					/>
				</li>
			))}
		</ul>
	);
}

/** Messages agents send on purpose, apart from what dine noticed by itself. */
function Events({ settings, busy, save }: { settings: NotifySettings; busy: boolean; save: Save }) {
	const messages = settings.events.filter((e) => e.kind === "message");
	const platform = settings.events.filter((e) => e.kind !== "message");
	return (
		<>
			<Fold title="Messages from your agents" icon={<Icon.mail size={16} />}>
				<Kinds settings={settings} list={messages} busy={busy} save={save} />
				<p class="hint">
					What an agent sends you because you asked, like "do this and notify me when done" (it runs <code>dine notify</code>), and the answers of workflows set to notify when done. Only ever to you, the agent's owner. Email needs a mail server, set below by an owner.
				</p>
			</Fold>
			<Fold title="Platform events" icon={<Icon.bell size={16} />}>
				<Kinds settings={settings} list={platform} busy={busy} save={save} />
				<p class="hint">What dine notices by itself: agents you started and, as an owner, machines and agents nobody signed in to start. In the bell only, one line per kind, unless you turn email or push on here.</p>
			</Fold>
		</>
	);
}

/** Where email goes, and whether this device shows push notifications. */
function Where({ dine, settings, busy, save }: { dine: Dine; settings: NotifySettings; busy: boolean; save: Save }) {
	const [address, setAddress] = useState(settings.address ?? "");
	const [pushError, setPushError] = useState<string | null>(null);
	const [, tick] = useState(0);
	return (
		<Fold title="Where they go" icon={<Icon.mail size={16} />}>
			{settings.address_editable ? (
				<form
					class="panel"
					onSubmit={(e) => {
						e.preventDefault();
						void save({ ...prefsWith(settings, null, "email", true), address: address.trim() || null }, address.trim() ? `Email goes to ${address.trim()}` : "No email address");
					}}
				>
					<div class="field">
						<label for="notify-address">
							<Icon.mail size={14} />
							Where your email goes
						</label>
						<input id="notify-address" class="input" type="email" inputMode="email" autoCapitalize="off" spellcheck={false} value={address} onInput={(e) => setAddress(e.currentTarget.value)} placeholder="alice@example.com" />
					</div>
					<Button class="btn-primary" type="submit" busy={busy} disabled={address.trim() === (settings.address ?? "")} icon={Icon.save}>
						Save
					</Button>
				</form>
			) : (
				<p class="hint head-with-icon">
					<Icon.mail size={16} />
					<span>Email goes to {settings.address}, the address you signed in with.</span>
				</p>
			)}
			<div class="panel">
				<span class="label head-with-icon">
					<Icon.monitor size={14} />
					Push on this device
				</span>
				{dine.notificationsOn ? (
					<p class="hint head-with-icon">
						<Icon.check size={16} />
						On: this device shows what you chose for Push.
					</p>
				) : (
					<Button onClick={() => dine.enableNotifications().then(() => tick((n) => n + 1), (e) => setPushError(e instanceof Error ? e.message : String(e)))} icon={Icon.bell}>
						Show push notifications here
					</Button>
				)}
				<p class="hint">Optional. Each device you turn it on for gets them; the bell in the app works without it.</p>
				{pushError && (
					<p class="error-text" role="alert">
						{pushError}
					</p>
				)}
			</div>
		</Fold>
	);
}

/** The mail server, set once by an owner. Saving sends the password with the rest, to the machine that will send. */
function MailServer({ dine, machines, settings, onSaved }: { dine: Dine; machines: MachineState[]; settings: NotifySettings; onSaved: (s: NotifySettings) => void }) {
	const s = settings.smtp;
	const [host, setHost] = useState(s?.host ?? "");
	const [port, setPort] = useState(String(s?.port ?? 587));
	const [security, setSecurity] = useState<Smtp["security"]>(s?.security ?? "start_tls");
	const [username, setUsername] = useState(s?.username ?? "");
	const [from, setFrom] = useState(s?.from ?? "");
	const [password, setPassword] = useState("");
	const firstOnline = machines.find((m) => m.link === "online");
	const [sender, setSender] = useState(s?.machine && machines.some((m) => m.machine.id === s.machine) ? s.machine : (firstOnline?.machine.id ?? ""));
	const [held, setHeld] = useState<boolean | null>(null);
	const [busy, setBusy] = useState<"save" | "test" | "off" | null>(null);
	const [error, setError] = useState<string | null>(null);
	const target = machines.find((m) => m.machine.id === sender);
	const sendsNow = machines.find((m) => m.machine.id === s?.machine);

	// Whether the machine that sends holds a password: only it can say.
	useEffect(() => {
		setHeld(null);
		if (!sendsNow || sendsNow.link !== "online") return;
		void dine.request(sendsNow.machine, { op: "notify_get" }).then((r) => r.result === "notify" && setHeld(r.settings.password_here), () => {});
	}, [sendsNow?.machine.id, sendsNow?.link, s?.host]);

	const run = async (what: "save" | "test" | "off", m: MachineState | undefined, go: (m: MachineState) => Promise<void>) => {
		if (!m || m.link !== "online") return setError(`${m?.machine.name ?? "That machine"} is offline. Pick one that is online.`);
		setBusy(what);
		try {
			await go(m);
			setError(null);
		} catch (e) {
			setError(inPlainWords(e instanceof Error ? e.message : String(e), m.machine.name));
		} finally {
			setBusy(null);
		}
	};

	const save = () =>
		run("save", target, async (m) => {
			const smtp: Smtp = { host: host.trim(), port: Number(port), security, username: username.trim(), from: from.trim(), machine: m.machine.id };
			const r = reply(await dine.request(m.machine, { op: "smtp_set", smtp, ...(password ? { password } : {}) }));
			// The password went with the request; nothing of it stays here.
			setPassword("");
			setHeld(r.password_here);
			onSaved(r);
			toast(`Email is sent from ${m.machine.name}`);
		});

	const test = () =>
		run("test", sendsNow, async (m) => {
			const r = await dine.request(m.machine, { op: "smtp_test" });
			if (r.result === "error") throw new Error(r.message);
			toast(`Sent to ${settings.address ?? "your address"}`);
		});

	const off = () =>
		run("off", sendsNow ?? firstOnline, async (m) => {
			onSaved(reply(await dine.request(m.machine, { op: "smtp_set", smtp: null })));
			setPassword("");
			setHeld(false);
			toast("Email is off");
		});

	const needsPassword = username.trim() !== "" && !(held && sender === s?.machine);
	const complete = host.trim() && from.trim() && Number(port) > 0 && (!needsPassword || password);

	return (
		<Fold title="Mail server" icon={<Icon.server size={16} />} note={s ? <span class="fold-count">{sendsNow ? `from ${sendsNow.machine.name}` : "on"}</span> : undefined}>
			<form
				class="panel"
				onSubmit={(e) => {
					e.preventDefault();
					void save();
				}}
			>
				<div class="field-pair">
					<div class="field">
						<label for="smtp-host">
							<Icon.server size={14} />
							Server
						</label>
						<input id="smtp-host" class="input" autoCapitalize="off" spellcheck={false} value={host} onInput={(e) => setHost(e.currentTarget.value)} placeholder="smtp.example.com" />
					</div>
					<div class="field">
						<label for="smtp-port">
							<Icon.hash size={14} />
							Port
						</label>
						<input id="smtp-port" class="input" inputMode="numeric" value={port} onInput={(e) => setPort(e.currentTarget.value.replace(/\D/g, ""))} />
					</div>
				</div>
				<div class="field">
					<span class="label head-with-icon" id="smtp-sec">
						<Icon.lock size={14} />
						Security
					</span>
					<Segmented
						label="Security"
						value={security}
						options={[
							{ value: "start_tls", label: "STARTTLS" },
							{ value: "tls", label: "TLS" },
						]}
						onChange={(v) => {
							setSecurity(v);
							if (port === "587" && v === "tls") setPort("465");
							if (port === "465" && v === "start_tls") setPort("587");
						}}
					/>
				</div>
				<div class="field-pair">
					<div class="field">
						<label for="smtp-user">
							<Icon.person size={14} />
							User name
						</label>
						<input id="smtp-user" class="input" autoCapitalize="off" autoComplete="off" spellcheck={false} value={username} onInput={(e) => setUsername(e.currentTarget.value)} placeholder="dine@example.com" />
					</div>
					<div class="field">
						<label for="smtp-password">
							<Icon.key size={14} />
							Password
						</label>
						<input id="smtp-password" class="input" type="password" autoComplete="new-password" value={password} onInput={(e) => setPassword(e.currentTarget.value)} placeholder={held && sender === s?.machine ? "Kept; type to replace" : "App password"} />
					</div>
				</div>
				<div class="field">
					<label for="smtp-from">
						<Icon.at size={14} />
						Sender address
					</label>
					<input id="smtp-from" class="input" type="email" inputMode="email" autoCapitalize="off" spellcheck={false} value={from} onInput={(e) => setFrom(e.currentTarget.value)} placeholder="dine@example.com" />
				</div>
				{machines.length > 1 && (
					<div class="field">
						<span class="label head-with-icon" id="smtp-machine">
							<Icon.server size={14} />
							Sends from
						</span>
						<Segmented
							label="Sends from"
							value={sender}
							onChange={setSender}
							options={machines.map((m) => ({ value: m.machine.id, icon: <OsMark os={m.os} size={15} />, label: m.link === "online" ? m.machine.name : `${m.machine.name}, ${m.link}`, disabled: m.link !== "online" }))}
						/>
					</div>
				)}
				{held && sendsNow && (
					<p class="hint head-with-icon">
						<Icon.lock size={16} />
						<span>Password kept on {sendsNow.machine.name} only.</span>
					</p>
				)}
				{error && (
					<p class="error-text" role="alert">
						{error}
					</p>
				)}
				<div class="panel-actions notify-actions">
					<Button class="btn-primary" type="submit" busy={busy === "save"} disabled={!!busy || !complete} icon={Icon.save}>
						Save
					</Button>
					{s && (
						<Button busy={busy === "test"} disabled={!!busy} icon={Icon.mail} onClick={() => void test()}>
							Send test email
						</Button>
					)}
					{s && (
						<Button class="btn-quiet" busy={busy === "off"} disabled={!!busy} icon={Icon.power} onClick={() => void off()}>
							Turn email off
						</Button>
					)}
				</div>
				<p class="hint">The password goes to {target?.machine.name ?? "the machine"} with Save, over the encrypted link, and stays there: not in this browser, not in the profile, never in a sandbox. With Gmail or Fastmail, use an app password.</p>
			</form>
		</Fold>
	);
}
