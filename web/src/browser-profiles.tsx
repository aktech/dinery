// Settings > Browser profiles: the person's Chrome profiles. Each is their
// sign-ins (cookies and local storage), kept sealed on the control plane;
// an agent's Chrome starts on one only when it is chosen for that agent.
// New and Update open Chrome in a short-lived sandbox the person drives
// from the app (the browser view with a Save bar); Import takes the
// cookies and local storage of a Chrome profile folder on this computer.

import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { ChromeProfile, MachineInfo, Network, ProfileUse } from "./types";
import { ConfirmButton } from "./confirm";
import { Detail, SettingsRow, SettingsRows } from "./settings-row";
import { ChromeMark } from "./logos/marks";
import { inPlainWords } from "./machine-error";
import { goTo, Link } from "./link";
import { Disclosure } from "./disclosure";
import { Combobox } from "./combobox";
import { blockedSites, browserIssues, browserSummary, lastUse, pickProfile, profileFiles, savedLine, sitesLine, tar } from "./chrome-profiles-view";
import { Button, Icon, toast } from "./ui";
import { ago } from "./changes-view";
import "./browser-profiles.css";

export function ProfileMark({ size = 18 }: { size?: number }) {
	return (
		<span class="cred-icon cred-chrome">
			<ChromeMark size={size} />
		</span>
	);
}

/** The person's profiles and their uses, read from `machine` (the control plane). */
export function useChromeProfiles(dine: Dine, machine: MachineInfo | undefined) {
	const [data, setData] = useState<{ profiles: ChromeProfile[]; uses: ProfileUse[] } | null>(null);
	const [error, setError] = useState<string | null>(null);
	const load = async () => {
		if (!machine) return;
		try {
			const r = await dine.request(machine, { op: "chrome_profile_list" });
			if (r.result === "error") throw new Error(r.message.includes("unknown variant") ? `${machine.name} runs an older dine without Chrome profiles; update dine there.` : r.message);
			if (r.result === "chrome_profiles") setData({ profiles: r.profiles, uses: r.uses });
			setError(null);
		} catch (e) {
			setError(inPlainWords(e instanceof Error ? e.message : String(e), machine.name));
		}
	};
	useEffect(() => void load(), [machine?.id]);
	return { data, error, reload: load };
}

/** Opens a sign-in on `machine` and shows its Chrome with the Save bar. */
export async function openSignIn(dine: Dine, machine: MachineInfo, name: string, update: boolean) {
	const r = await withTimeout(dine.request(machine, { op: "chrome_profile_sign_in", name, update }), SIGNIN_ANSWER, `${machine.name} did not answer in ${SIGNIN_ANSWER / 1000} s; nothing was opened`);
	if (r.result === "error") throw new Error(r.message);
	if (r.result !== "created") throw new Error("unexpected reply");
	goTo({ name: "browser", machine: machine.id, agent: r.agent });
}

/** How long Open Chrome waits for the machine to make the sign-in's sandbox. */
const SIGNIN_ANSWER = 60_000;

function withTimeout<T>(p: Promise<T>, ms: number, why: string): Promise<T> {
	let t: ReturnType<typeof setTimeout> | undefined;
	const late = new Promise<never>((_, reject) => (t = setTimeout(() => reject(new Error(why)), ms)));
	return Promise.race([p, late]).finally(() => clearTimeout(t));
}

export function BrowserProfiles({ dine, machine, head }: { dine: Dine; machine: MachineInfo; head: (action: ComponentChildren) => ComponentChildren }) {
	const { data, error, reload } = useChromeProfiles(dine, machine);
	const [busy, setBusy] = useState(false);
	const [naming, setNaming] = useState(false);
	const folder = useRef<HTMLInputElement>(null);
	const act = async (f: () => Promise<unknown>) => {
		setBusy(true);
		try {
			await f();
		} catch (e) {
			toast(inPlainWords(e instanceof Error ? e.message : String(e), machine.name), "bad");
		} finally {
			setBusy(false);
		}
	};
	const ask = async (req: Parameters<Dine["request"]>[1], done: string) => {
		const r = await dine.request(machine, req);
		if (r.result === "error") throw new Error(r.message);
		toast(done);
		await reload();
	};
	const importFolder = (list: FileList | null) =>
		void act(async () => {
			const all = [...(list ?? [])];
			const picked = profileFiles(all.map((f) => f.webkitRelativePath || f.name));
			if ("error" in picked) throw new Error(picked.error);
			const byPath = new Map(all.map((f) => [f.webkitRelativePath || f.name, f]));
			const files = await Promise.all(picked.files.map(async ([from, path]) => ({ path, data: new Uint8Array(await byPath.get(from)!.arrayBuffer()) })));
			const name = freeName(data?.profiles ?? [], "Imported");
			const r = await dine.request(machine, { op: "chrome_profile_import", name, archive: base64(tar(files)) });
			if (r.result === "error") throw new Error(r.message);
			if (r.result !== "chrome_profile_saved") throw new Error("unexpected reply");
			const p = r.profile;
			toast(savedLine(p), p.locked_cookies || !p.sites.length ? "bad" : "ok");
			await reload();
		}).finally(() => folder.current && (folder.current.value = ""));
	return (
		<section class="section chrome-page">
			{head(
				<div class="list-head-actions">
					<Button class="btn-quiet" icon={Icon.download} disabled={busy} title="Takes the cookies and local storage of a Chrome profile folder on this computer" onClick={() => folder.current?.click()}>
						Import
					</Button>
					<Button class="btn-primary" icon={Icon.plus} disabled={busy} onClick={() => setNaming(true)}>
						New Chrome profile
					</Button>
				</div>,
			)}
			<p class="hint">An agent's Chrome is signed in as you only when you choose one of these for it. Its network must still let it reach each site.</p>
			<input ref={folder} type="file" class="visually-hidden" tabIndex={-1} aria-hidden="true" {...{ webkitdirectory: "" }} onChange={(e) => importFolder(e.currentTarget.files)} />
			{naming && (
				<NameForm
					machine={machine.name}
					taken={(data?.profiles ?? []).map((p) => p.name)}
					busy={busy}
					onCancel={() => setNaming(false)}
					onStart={(name) => void act(() => openSignIn(dine, machine, name, false))}
				/>
			)}
			{error && (
				<p class="error-text section-error" role="alert">
					{error}
				</p>
			)}
			{!data && !error && <span class="skeleton" style="height: 120px" />}
			{data && data.profiles.length === 0 && !naming && (
				<div class="panel empty-panel">
					<ProfileMark size={20} />
					<p class="hint">No Chrome profiles. Make one, sign in to the sites an agent should use as you, and choose it under Browser when you start the agent.</p>
				</div>
			)}
			{data && data.profiles.length > 0 && (
				<SettingsRows toggle="Read-only" label="Chrome profiles">
					{data.profiles.map((p) => (
						<ProfileRow
							key={p.id}
							p={p}
							uses={data.uses.filter((u) => u.profile === p.id)}
							busy={busy}
							onReadOnly={(on) => void act(() => ask({ op: "chrome_profile_set", profile: p.name, read_only: on }, on ? `${p.name} is read-only` : `${p.name} keeps what agents change`))}
							onUpdate={() => void act(() => openSignIn(dine, machine, p.name, true))}
							onRemove={() => void act(() => ask({ op: "chrome_profile_remove", profile: p.name }, `Removed ${p.name}`))}
						/>
					))}
				</SettingsRows>
			)}
		</section>
	);
}

function ProfileRow({ p, uses, busy, onReadOnly, onUpdate, onRemove }: { p: ChromeProfile; uses: ProfileUse[]; busy: boolean; onReadOnly: (on: boolean) => void; onUpdate: () => void; onRemove: () => void }) {
	const last = lastUse(uses, p.id);
	return (
		<SettingsRow
			mark={<ProfileMark />}
			title={p.name}
			badges={p.locked_cookies > 0 && <span class="badge cred-bad">{p.locked_cookies} locked</span>}
			toggle={<input type="checkbox" class="switch" role="switch" aria-label={`${p.name} is read-only`} checked={p.read_only} disabled={busy} onChange={(e) => onReadOnly(e.currentTarget.checked)} />}
			actions={
				<>
					<Button class="btn-quiet" icon={Icon.refresh} disabled={busy} title="Opens it in Chrome to sign in to more sites" onClick={onUpdate}>
						Update
					</Button>
					<ConfirmButton class="btn-quiet" disabled={busy} label={`Remove ${p.name}`} confirm="Remove?" title="No agent's Chrome starts on it again" icon={Icon.trash} onConfirm={onRemove}>
						Remove
					</ConfirmButton>
				</>
			}
			details={
				<>
					<dl>
						<Detail name="Signed in to">{p.sites.length ? p.sites.join(", ") : "No site yet"}</Detail>
						<Detail name="Cookies">{p.locked_cookies ? `${p.cookies}, of which ${p.locked_cookies} are sealed by the keychain of the computer they came from: no sandbox can use them. Sign in to those sites again with Update.` : String(p.cookies)}</Detail>
						<Detail name="Changed">{when(p.updated_ms)}</Detail>
					</dl>
					<UseList uses={uses} />
				</>
			}
		>
			<span class="row-sub">{sitesLine(p.sites)}</span>
			<span class="row-sub">{last ? `Last used ${when(last.started_ms)} by ${last.agent} on ${last.machine}` : "Not used by an agent yet"}</span>
		</SettingsRow>
	);
}

/** Which sandboxes had the profile, newest first: the record of its use. */
function UseList({ uses }: { uses: ProfileUse[] }) {
	if (!uses.length) return null;
	return (
		<table class="chrome-uses">
			<caption>Used by</caption>
			<thead>
				<tr>
					<th scope="col">Agent</th>
					<th scope="col">Machine</th>
					<th scope="col">Started</th>
					<th scope="col">Changes</th>
				</tr>
			</thead>
			<tbody>
				{uses.slice(0, 20).map((u) => (
					<tr key={`${u.workspace}-${u.started_ms}`}>
						<td>
							{u.agent}
							{u.started_by && <span class="chrome-use-by"> · {u.started_by}</span>}
						</td>
						<td>{u.machine}</td>
						<td class="num">{when(u.started_ms)}</td>
						<td>{u.ended_ms === undefined ? "Running" : u.saved ? "Kept" : "Not kept"}</td>
					</tr>
				))}
			</tbody>
		</table>
	);
}

function NameForm({ machine, taken, busy, onStart, onCancel }: { machine: string; taken: string[]; busy: boolean; onStart: (name: string) => void; onCancel: () => void }) {
	const [name, setName] = useState("");
	const clash = taken.includes(name.trim());
	return (
		<form
			class="panel chrome-new"
			onSubmit={(e) => {
				e.preventDefault();
				if (name.trim() && !clash) onStart(name.trim());
			}}
		>
			<div class="field">
				<label for="chrome-new-name">Name</label>
				<input id="chrome-new-name" class="input" value={name} maxLength={40} placeholder="Work" autoFocus onInput={(e) => setName(e.currentTarget.value)} onKeyDown={(e) => e.key === "Escape" && onCancel()} />
				{clash && <p class="error-text">You have a profile of that name: use its Update instead.</p>}
			</div>
			<p class="hint">Chrome opens in a sandbox of its own on {machine}, with no agent and no credentials. Sign in to your sites there, then press Save profile. Nothing is kept if you leave it, and it closes by itself after 30 minutes.</p>
			<div class="cred-form-actions">
				<Button type="button" class="btn-quiet" onClick={onCancel}>
					Cancel
				</Button>
				<Button type="submit" class="btn-primary" icon={Icon.globe} disabled={busy || !name.trim() || clash} busy={busy}>
					{busy ? `Opening on ${machine}…` : "Open Chrome"}
				</Button>
			</div>
		</form>
	);
}

function freeName(profiles: ChromeProfile[], base: string): string {
	const names = new Set(profiles.map((p) => p.name));
	if (!names.has(base)) return base;
	for (let n = 2; ; n++) if (!names.has(`${base} ${n}`)) return `${base} ${n}`;
}

function base64(b: Uint8Array): string {
	let s = "";
	for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
	return btoa(s);
}

const when = (ms: number) => ago(ms / 1000);

/** Under a sign-in's Chrome: keep what it is signed in to as the profile, or leave keeping nothing. */
export function SignInBar({ dine, machine, workspace, name, onLeaving }: { dine: Dine; machine: MachineInfo; workspace: string; name: string; onLeaving?: (leaving: boolean) => void }) {
	const [busy, setBusy] = useState<"save" | "cancel" | null>(null);
	const back = () => goTo({ name: "config", section: "browser-profiles" });
	const run = async (which: "save" | "cancel") => {
		setBusy(which);
		onLeaving?.(true);
		try {
			const r = await dine.request(machine, which === "save" ? { op: "chrome_profile_save", workspace } : { op: "remove", workspace });
			if (r.result === "error") throw new Error(r.message);
			if (r.result === "chrome_profile_saved") toast(savedLine(r.profile));
			back();
		} catch (e) {
			onLeaving?.(false);
			toast(inPlainWords(e instanceof Error ? e.message : String(e), machine.name), "bad");
		} finally {
			setBusy(null);
		}
	};
	return (
		<div class="signin-bar" role="region" aria-label={`Sign-in for ${name}`}>
			<ProfileMark size={16} />
			<p>Sign in to the sites an agent should use as you. Save profile keeps them as {name}; nothing is kept if you cancel.</p>
			<div class="signin-bar-actions">
				<Button class="btn-quiet" disabled={busy !== null} busy={busy === "cancel"} onClick={() => void run("cancel")}>
					Cancel
				</Button>
				<Button class="btn-primary" icon={Icon.save} disabled={busy !== null} busy={busy === "save"} onClick={() => void run("save")}>
					Save profile
				</Button>
			</div>
		</div>
	);
}

/**
 * Browser, in New agent, a workflow and a schedule: no Chrome profile (the
 * default), or any of the person's, each in a Chrome of its own. The first
 * chosen is the one the agent's browser tools drive. Says which chosen
 * profile's sites `network` blocks, and warns when the agent reads
 * untrusted content.
 */
export function BrowserField({ dine, value, onChange, network, untrusted, idPrefix = "browser", open }: { dine: Dine; value: string[]; onChange: (v: string[]) => void; network: Network | null; untrusted?: boolean; idPrefix?: string; open?: boolean }) {
	const cp = dine.fleetMachine();
	const { data, error } = useChromeProfiles(dine, cp?.link === "online" ? cp.machine : undefined);
	const { missing, blocked } = browserIssues(value, data?.profiles ?? null, network);
	const attention = missing.length ? `${missing.join(", ")} ${missing.length === 1 ? "is not one" : "are not"} of your Chrome profiles` : blocked.length ? `Its network blocks ${blocked.flatMap((b) => b.sites).join(", ")}` : value.length && untrusted ? "It reads untrusted content and is signed in as you" : null;
	const profiles = data?.profiles ?? [];
	return (
		<Disclosure section={`${idPrefix}-browser`} title="Browser" icon={<Icon.globe size={14} />} summary={{ text: browserSummary(value), attention }} open={open}>
			<div class="field" id={`${idPrefix}-profile`}>
				{profiles.length > 0 && (
					<SettingsRows toggle="Use" head={false} label="Chrome profiles">
						{profiles.map((p) => {
							const on = value.includes(p.name);
							return (
								<SettingsRow
									key={p.id}
									mark={<ProfileMark size={16} />}
									title={p.name}
									badges={
										<>
											{p.read_only && <span class="badge">Read-only</span>}
											{value[0] === p.name && value.length > 1 && (
												<span class="badge access-first" title="The agent's browser tools drive this Chrome; it reaches the others from a script">
													First: the browser tools drive it
												</span>
											)}
										</>
									}
									toggle={<input type="checkbox" class="switch" aria-label={`Sign the agent's Chrome in as ${p.name}`} checked={on} onChange={(e) => onChange(pickProfile(value, p.name, e.currentTarget.checked))} />}
								>
									<span class="row-sub">{sitesLine(p.sites)}</span>
								</SettingsRow>
							);
						})}
					</SettingsRows>
				)}
				<small class="hint">
					{value.length ? `Each profile chosen gets a Chrome of its own, signed in as you, and the agent drives them. ${value.length > 1 ? "Its browser tools drive the first; its skill says how to reach the others. " : ""}What it changes there (refreshed sign-ins) is kept when its sandbox stops, unless the profile is read-only.` : "The agent's Chrome is signed in as you only with a profile chosen here."}{" "}
					<Link to={{ name: "config", section: "browser-profiles" }} class="link">
						Browser profiles
					</Link>
				</small>
				{error && <p class="error-text">{error}</p>}
				{missing.length > 0 && (
					<p class="error-text">
						You have no Chrome profile named {missing.join(" or ")}; turn {missing.length === 1 ? "it" : "them"} off or choose another.{" "}
						<Button class="btn-quiet" onClick={() => onChange(value.filter((n) => !missing.includes(n)))}>
							Remove
						</Button>
					</p>
				)}
				{blocked.map((b) => (
					<p key={b.name} class="row-note cred-note is-invalid">
						<Icon.alert size={14} />
						Its network does not reach {b.sites.join(", ")} ({b.name}). Allow {b.sites.length === 1 ? "it" : "them"} under Network, or the agent cannot use those sign-ins.
					</p>
				))}
				{value.length > 0 && untrusted && (
					<p class="row-note cred-note is-invalid">
						<Icon.alert size={14} />
						It reads untrusted content, and what it reads could make it act on these sites as you. Choose None, or a read-only profile signed in only where it must be.
					</p>
				)}
			</div>
		</Disclosure>
	);
}
