// Agent defaults, a section of Settings: the agent profile every agent
// gets on every machine (git identity, instructions, skills and memory),
// read from the machine picked. Any online machine can change it; the
// fleet carries the change to the rest.

import { identityChanges } from "./identity-form";
import { SettingsRow, SettingsRows, ToggleRow } from "./settings-row";
import { Fold, LONG, useFilter } from "./fold";
import { useEffect, useState } from "preact/hooks";
import type { ComponentChildren, JSX } from "preact";
import type { Dine } from "./dine";
import { useMe } from "./use-me";
import type { MachineInfo, Profile as ProfileData, ProfileChange } from "./types";
import { editable, groupFiles, listPlugins } from "./profile-files";
import { goTo } from "./link";
import { HeaderSub } from "./page-header";
import { ConfirmButton } from "./confirm";
import { inPlainWords } from "./machine-error";
import { Button, Command, Icon, toast } from "./ui";
import { fleetIdentity, identityLine, yourAgentsIdentity } from "./agent-identity";
import { NetworkField, useNetworkDraft } from "./network-field";
import { defaultNetwork } from "./network";
import { sizeText } from "./files";
import type { Network, ProfileShare, ShareItem, ShareWith, SharedWithMe } from "./types";
import { ItemPick, PickBar, ShareButton, type Pick } from "./share";
import { others, placedLine, profileShared, toProfileShare } from "./share-view.ts";

function kb(bytes: number): string {
	return bytes < 1024 ? `${bytes} B` : `${(bytes / 1024).toFixed(1)} KB`;
}

/** Where a profile error shows: beside what failed. */
type At = "load" | "git" | "own" | "network" | "skills" | "memory" | "editor";

/** `machine` is the one picked: the profile is read from and changed on it. With `file`, that file shows in the editor. */
export function AgentDefaults({ dine, machine, head, file }: { dine: Dine; machine: MachineInfo; head: JSX.Element; file?: string }) {
	const states = [...dine.states.values()];
	const online = states.find((s) => s.machine.id === machine.id && s.link === "online");
	const connecting = !online && states.some((s) => s.machine.id === machine.id && s.link === "connecting");
	const [profile, setProfile] = useState<ProfileData | null>(null);
	// The machine's own limit: the app keeps none of its own.
	const [maxFile, setMaxFile] = useState<number | undefined>();
	const [error, setError] = useState<{ at: At; text: string } | null>(null);
	const fail = (at: At, e: unknown) => setError({ at, text: inPlainWords(e instanceof Error ? e.message : String(e), online?.machine.name ?? "the machine") });
	const [busy, setBusy] = useState(false);
	const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
	const pick: Pick = {
		picked,
		toggle: (k) =>
			setPicked((p) => {
				const n = new Set(p);
				n.has(k) ? n.delete(k) : n.add(k);
				return n;
			}),
	};
	/** The file the address opens, once its contents are read from the machine. */
	const [editing, setEditing] = useState<{ path: string; agent: string; text: string } | null>(null);
	const edit = (path: string) => goTo({ name: "config", section: "agent-defaults", machine: machine.id, file: path });
	const closeEditor = () => goTo({ name: "config", section: "agent-defaults", machine: machine.id }, { replace: true });
	const can = file && profile ? editable(file, profile.files) : null;
	useEffect(() => {
		setEditing(null);
		if (!file || !profile || !can) return;
		const ref = profile.files[file];
		if (!ref) return setEditing({ path: file, agent: can.agent, text: "" });
		if (!online) return;
		let live = true;
		readFile(dine, online.machine, ref.sha256, ref.size).then(
			(text) => live && setEditing({ path: file, agent: can.agent, text }),
			(e) => live && fail("load", e),
		);
		return () => {
			live = false;
		};
	}, [file, !!profile, !!can, online?.machine.id]);
	const [openMemory, setOpenMemory] = useState<string | null>(null);
	// The fleet-wide identity, the one `dine profile show` prints.
	const [name, setName] = useState("");
	const [email, setEmail] = useState("");
	// The signed-in person's own identity, for the agents they start.
	const [ownName, setOwnName] = useState("");
	const [ownEmail, setOwnEmail] = useState("");
	// Whether the person's own identity is on: it is while they have one saved, until switched off here.
	const [ownOn, setOwnOn] = useState(false);
	/** The signed-in person, when the proxy named one. */
	const me = useMe(dine, online?.machine);
	useEffect(() => {
		if (!profile) return;
		setName(profile.git_name ?? "");
		setEmail(profile.git_email ?? "");
		const own = me?.email ? profile.identities?.[me.email] : undefined;
		setOwnName(own?.name ?? "");
		setOwnEmail(own?.email ?? "");
		setOwnOn(!!own);
	}, [profile?.updated, me?.email]);
	/** Every online machine's copy of the profile, to say when they do not agree. */
	const [copies, setCopies] = useState<{ machine: string; profile: ProfileData }[]>([]);
	const onlineIds = states.filter((s) => s.link === "online").map((s) => s.machine.id).join(" ");
	useEffect(() => {
		if (!profile) return;
		const others = states.filter((s) => s.link === "online" && s.machine.id !== machine.id);
		void Promise.all(others.map((s) => dine.request(s.machine, { op: "profile_get" }).then((r) => (r.result === "profile" ? { machine: s.machine.name, profile: r.profile } : null), () => null))).then((read) =>
			setCopies(read.filter((r) => r !== null)),
		);
	}, [profile?.updated, onlineIds]);

	// Bumped by Try again, to read the profile once more.
	const [attempt, setAttempt] = useState(0);
	useEffect(() => {
		if (!online) return;
		dine
			.request(online.machine, { op: "profile_get" })
			.then((r) => {
				if (r.result !== "profile") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
				setProfile(r.profile);
				setMaxFile(r.max_file);
			})
			.catch((e) => fail("load", e));
	}, [online?.machine.id, attempt]);

	const change = async (at: At, ...changes: ProfileChange[]) => {
		if (!online) return false;
		setBusy(true);
		setError(null);
		try {
			for (const c of changes) {
				const r = await dine.request(online.machine, { op: "profile_update", change: c });
				if (r.result !== "profile") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
				setProfile(r.profile);
			}
			toast(saidProfile(changes[0]));
			return true;
		} catch (e) {
			fail(at, e);
			return false;
		} finally {
			setBusy(false);
		}
	};
	/** The error of one place on the screen, read out when it appears. */
	const err = (at: At) => (error?.at === at ? <p class="error-text section-error" role="alert">{error.text}</p> : null);

	if (file && profile && editing?.path === file)
		return (
			<Editor
				key={file}
				maxFile={maxFile}
				path={editing.path}
				agent={editing.agent}
				initial={editing.text}
				exists={editing.path in profile.files}
				busy={busy}
				error={error?.at === "editor" ? error.text : null}
				onSave={async (body) => (await change("editor", { change: "put_files", files: { [editing.path]: body } })) && closeEditor()}
				onDelete={async () => (await change("editor", { change: "remove_file", path: editing.path })) && closeEditor()}
			/>
		);
	if (file && (!profile || can))
		return (
			<main class="content editor-screen">
				{error?.at === "load" ? (
					<p class="settings-failed" role="alert">
						<Icon.alert size={18} />
						<span>{error.text}</span>
					</p>
				) : (
					<span class="skeleton" style="height: 320px" />
				)}
			</main>
		);
	if (file)
		return (
			<main class="content editor-screen">
				<p class="settings-failed" role="alert">
					<Icon.alert size={18} />
					<span>The profile has no file {file}.</span>
				</p>
			</main>
		);

	const g = profile ? groupFiles(profile.files) : null;
	const plugins = profile ? listPlugins(profile.plugins, profile.files) : [];
	const people = profile ? others(profile.users, me?.email ?? null) : [];
	const shareTo = (...c: ProfileChange[]) => change("skills", ...c);
	const gitChanged = profile !== null && (name.trim() !== (profile.git_name ?? "") || email.trim() !== (profile.git_email ?? ""));
	const own = me?.email ? profile?.identities?.[me.email] : undefined;
	const ownChanged = ownName.trim() !== (own?.name ?? "") || ownEmail.trim() !== (own?.email ?? "");
	/** Only an owner (or a device) changes what the whole fleet commits as. */
	const mayEditFleet = me !== null && me.role === "owner";
	const fleet = profile ? fleetIdentity([{ machine: machine.name, profile }, ...copies]) : null;
	const yours = profile && me ? yourAgentsIdentity(profile, me) : null;
	const idForm = identityChanges({ fleet: { name: profile?.git_name ?? "", email: profile?.git_email ?? "" }, own: own ? { name: own.name, email: own.email } : null, user: me?.email ?? null, mayEditFleet }, { name, email, ownOn, ownName, ownEmail });

	return (
			<main class="content settings-page set-section">
				{head}
				{error?.at === "load" && (
					<div class="load-failed">
						<p class="settings-failed" role="alert">
							<Icon.alert size={18} />
							<span>{error.text}</span>
						</p>
						<Button
							class="btn-quiet"
							onClick={() => {
								setError(null);
								setAttempt((n) => n + 1);
							}}
							icon={Icon.refresh}
						>
							Try again
						</Button>
					</div>
				)}
				{!online && !connecting && (
					<p class="settings-note" role="status">
						<Icon.unplugged size={18} />
						<span>No machine is online, so the profile cannot be read or changed. It opens here once one of your machines is back.</span>
					</p>
				)}
				{(connecting || (online && !profile && error?.at !== "load")) && (
					<div class="profile-loading" role="status">
						<p class="hint">{online ? `Reading the profile from ${online.machine.name}…` : "Connecting to your machines…"}</p>
						<span class="skeleton" style="height: 26px; width: 140px" />
						<span class="skeleton" style="height: 216px" />
						<span class="skeleton" style="height: 26px; width: 220px" />
						<span class="skeleton" style="height: 240px" />
					</div>
				)}
				{profile && g && fleet && (
					<>
					<section class="id-card" aria-labelledby="git-identity-h">
						<div class="id-card-head">
							<h2 id="git-identity-h">Git identity</h2>
							<p>Agents on every machine commit with this name and email.</p>
						</div>
						<div class="id-card-body">
							{fleet.differs && (
								<div class="settings-note identity-differs" role="status">
									<Icon.alert size={18} />
									<div>
										<span>Your machines do not agree yet. Each commits as its own copy says:</span>
										<ul>
											{fleet.differs.map((d) => (
												<li key={d.machine}>
													<strong>{d.machine}</strong>: <span class="mono">{d.line}</span>
												</li>
											))}
										</ul>
									</div>
								</div>
							)}
							<div class="field-pair">
								<div class="field">
									<label for="git-name">Name</label>
									<input id="git-name" class="input" autoComplete="off" disabled={!mayEditFleet} value={name} onInput={(e) => setName(e.currentTarget.value)} placeholder="Alice Example" />
								</div>
								<div class="field">
									<label for="git-email">Email</label>
									<input id="git-email" class="input" type="email" inputMode="email" autoComplete="off" autoCapitalize="off" spellcheck={false} disabled={!mayEditFleet} value={email} onInput={(e) => setEmail(e.currentTarget.value)} placeholder="alice@example.com" />
								</div>
							</div>
							<p class="id-preview" aria-label="Commits look like">
								<Icon.branch size={14} />
								<span class="mono">{name.trim() || email.trim() ? `${name.trim() || "?"} <${email.trim() || "?"}>` : "Not set: each machine uses its own git identity"}</span>
							</p>
							{!mayEditFleet && <p class="hint">Only an owner can change the identity every agent gets.</p>}
							{err("git")}
						</div>
						{me?.email && (
							<div class="id-card-own">
								<label class="id-own-row">
									<input class="switch" type="checkbox" role="switch" checked={ownOn} disabled={busy} onChange={(e) => setOwnOn(e.currentTarget.checked)} />
									<span>
										<span class="id-own-title">Use my own identity for agents I start</span>
										<span class="id-own-sub">{me.role === "owner" ? "Other people's agents keep the identity above." : "Without one, the agents you start have no git identity."}</span>
									</span>
								</label>
								{ownOn && (
									<div class="field-pair">
										<div class="field">
											<label for="own-git-name">Your name</label>
											<input id="own-git-name" class="input" autoComplete="name" value={ownName} onInput={(e) => setOwnName(e.currentTarget.value)} placeholder={profile.git_name ?? "Alice Example"} />
										</div>
										<div class="field">
											<label for="own-git-email">Your email</label>
											<input id="own-git-email" class="input" type="email" inputMode="email" autoComplete="email" autoCapitalize="off" spellcheck={false} value={ownEmail} onInput={(e) => setOwnEmail(e.currentTarget.value)} placeholder={profile.git_email ?? "alice@example.com"} />
										</div>
									</div>
								)}
								{err("own")}
							</div>
						)}
					</section>
					<div class="id-actions">
						<Button
							type="button"
							class="btn-quiet"
							disabled={busy || (!idForm.changes.length && ownOn === !!own && ownName === (own?.name ?? "") && ownEmail === (own?.email ?? ""))}
							onClick={() => {
								setName(profile.git_name ?? "");
								setEmail(profile.git_email ?? "");
								setOwnName(own?.name ?? "");
								setOwnEmail(own?.email ?? "");
								setOwnOn(!!own);
							}}
						>
							Discard
						</Button>
						<Button class="btn-primary" type="button" disabled={busy || !idForm.ready} onClick={() => void change(idForm.changes.some((c) => c.change === "git") ? "git" : "own", ...idForm.changes)}>
							Save changes
						</Button>
					</div>
					</>
				)}
				{profile && (
					<Fold title="Network" icon={<Icon.network size={16} />}>
						<NetworkDefault
							profile={profile}
							me={me}
							busy={busy}
							err={err("network")}
							onSave={async (network) => {
								if (!online) return;
								setBusy(true);
								setError(null);
								try {
									const r = await dine.request(online.machine, { op: "net_default_set", network });
									if (r.result !== "profile") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
									setProfile(r.profile);
									toast(network ? "Saved the default network" : "New agents get the public internet");
								} catch (e) {
									fail("network", e);
								} finally {
									setBusy(false);
								}
							}}
						/>
					</Fold>
				)}
				{profile && g && (
					<>
						<p class="hint">Every agent you start, on every machine, gets these. Changes reach your running agents within seconds.</p>
						<Fold title="Instructions" icon={<Icon.file size={16} />} count={g.instructions.length}>
							<ul class="rows">
								{g.instructions.map((i) => (
									<li class="row row-with-share" key={i.path}>
										<button class="file-btn" onClick={() => edit(i.path)} aria-label={`Edit ${i.agent} instructions`}>
											<span class="row-lead">
												<span class="row-icon">
													<Icon.file size={18} />
												</span>
												<span class="row-main">
													<span class="row-title">{i.agent}</span>
													<span class="row-sub mono">~/{i.path}</span>
												</span>
											</span>
											<span class={`file-state${i.size === null ? " unset" : ""}`}>{i.size === null ? "Not set" : kb(i.size)}</span>
											<Icon.chevron size={16} />
										</button>
										{i.size !== null && <ItemPick item={{ kind: "file", path: i.path }} name={`${i.agent} instructions`} pick={pick} shares={profile.shares} people={people} busy={busy} change={shareTo} />}
									</li>
								))}
							</ul>
						</Fold>

						<Fold title="Sharing" icon={<Icon.share size={16} />}>
							<SettingsRows label="Sharing">
								<SettingsRow
									mark={
										<span class="row-icon">
											<Icon.users size={18} />
										</span>
									}
									title="Your whole profile"
									actions={<ShareButton what="your whole profile" useWord="use" oneAccess value={profileShared(profile.shares)} people={people} disabled={busy} onSave={(v) => change("skills", shareChange({ kind: "profile" }, v))} />}
								>
									<span class="row-sub">Instructions, skills, agents and commands. Memory and plugins stay yours.</span>
								</SettingsRow>
							</SettingsRows>
						</Fold>

						<Skills skills={g.skills} busy={busy} err={err("skills")} change={change} pick={pick} shares={profile.shares} people={people} shareTo={shareTo} />

						<SharedWithYou items={profile.shared_with_me ?? []} />

						<Fold title="Claude Code plugins" icon={<Icon.plugin size={16} />} count={plugins.length} defaultOpen={plugins.length <= LONG}>
							{plugins.length === 0 && <p class="hint">None. Sandboxes get only the plugins you add, not every plugin enabled on your machine.</p>}
							<ul class="rows">
								{plugins.map((p) => (
									<li class="row" key={p.id}>
										<div class="file-row">
											<span class="row-lead">
												<span class="row-icon">
													<Icon.plugin size={18} />
												</span>
												<span class="row-main">
													<span class="row-title">{p.name}</span>
													<span class="row-sub">
														{p.version}
														{p.commit ? `, commit ${p.commit}` : ""}, from {p.from}, {p.files === 1 ? "1 file" : `${p.files} files`}, {kb(p.size)}
													</span>
												</span>
											</span>
										</div>
									</li>
								))}
							</ul>
							<p class="hint">Enabled in every sandbox, pinned to these versions. On the machine a plugin is installed on, add it, or take it away:</p>
							<Command text="dine profile plugins add NAME" />
							<Command text="dine profile plugins remove NAME" />
						</Fold>

						<Fold title="Learned memory" icon={<Icon.memory size={16} />} count={g.memories.length} defaultOpen={g.memories.length <= LONG}>
							<ul class="toggles">
								<li>
									<ToggleRow mark={<span class="row-icon"><Icon.memory size={18} /></span>} title="Learn from agents" detail={<>{profile.learn ? "What your agents remember reaches every agent you start" : "What agents remember stays in their sandbox"}</>} aria-label="Learn memory from agents" checked={profile.learn} disabled={busy} onChange={() => void change("memory", { change: "learn", on: !profile.learn })} />
								</li>
							</ul>
							<p class="hint learn-risk">
								<Icon.alert size={14} />
								<span>A repository that tricks one of your agents could then leave notes that every agent you start follows.</span>
							</p>
							{err("memory")}
							{g.memories.length === 0 ? (
								<div class="panel empty-panel">
									<Icon.memory size={20} />
									<p class="hint">No project memory yet. What Claude Code remembers about a repository shows here.</p>
								</div>
							) : (
								<ul class="rows">
									{g.memories.map((m) => {
										const open = openMemory === m.key;
										return (
											<li class="row" key={m.key}>
												<button class="file-btn memory-btn" aria-expanded={open} onClick={() => setOpenMemory(open ? null : m.key)}>
													<span class="row-lead">
														<span class="row-icon">
															<Icon.repo size={18} />
														</span>
														<span class="row-main">
															<span class="row-title">{m.repo}</span>
															<span class="row-sub">
																{m.files.length === 1 ? "1 file" : `${m.files.length} files`}, {kb(m.size)}
															</span>
														</span>
													</span>
													<span />
													<Icon.chevron size={16} />
												</button>
												{open && (
													<ul class="memory-files">
														{m.files.map((path) => (
															<li key={path} class="row-with-share">
																<button class="file-btn" onClick={() => edit(path)}>
																	<span class="row-lead">
																		<span class="row-icon">
																			<Icon.file size={18} />
																		</span>
																		<span class="row-main">
																			<span class="row-title mono">{path.split("/").pop()}</span>
																		</span>
																	</span>
																	<span class="file-state">{kb(profile.files[path].size)}</span>
																	<Icon.chevron size={16} />
																</button>
																<ItemPick item={{ kind: "file", path }} name={`the memory file ${path.split("/").pop()} of ${m.repo}`} pick={pick} shares={profile.shares} people={people} busy={busy} change={shareTo} />
															</li>
														))}
														<li class="file-row">
															<span class="hint">Removing it takes it from every agent.</span>
															<ConfirmButton class="btn-quiet" disabled={busy} label={`Remove the memory of ${m.repo}`} confirm="Remove everywhere?" onConfirm={() => void change("memory", ...m.files.map((path): ProfileChange => ({ change: "remove_file", path })))} icon={Icon.trash}>
																Remove
															</ConfirmButton>
														</li>
													</ul>
												)}
											</li>
										);
									})}
								</ul>
							)}
						</Fold>

						{g.other.length > 0 && (
							<Fold title="Agents, commands and prompts" icon={<Icon.bot size={16} />} count={g.other.length} defaultOpen={g.other.length <= LONG}>
								<ul class="rows">
									{g.other.map((o) => (
										<li class="row row-with-share" key={o.path}>
											<button class="file-btn" onClick={() => edit(o.path)}>
												<span class="row-lead">
													<span class="row-icon">
														<Icon.file size={18} />
													</span>
													<span class="row-main">
														<span class="row-title mono">~/{o.path}</span>
													</span>
												</span>
												<span class="file-state">{kb(profile.files[o.path].size)}</span>
												<Icon.chevron size={16} />
											</button>
											<ItemPick item={{ kind: "file", path: o.path }} name={`~/${o.path}`} pick={pick} shares={profile.shares} people={people} busy={busy} change={shareTo} />
										</li>
									))}
								</ul>
							</Fold>
						)}

						<PickBar pick={pick} people={people} busy={busy} clear={() => setPicked(new Set())} change={shareTo} />

						<Fold title="From a machine" icon={<Icon.download size={16} />} defaultOpen={false}>
							<div class="panel">
								<p class="hint">Copy skills, agents, commands and prompts from your home directory, and your git identity. Your own CLAUDE.md, AGENTS.md and memory stay on your machine: sandboxes get dine's short instructions instead.</p>
								<Command text="dine profile import" />
								<p class="hint">To give sandboxes instructions of your own, read after dine's, name a file written for them:</p>
								<Command text="dine profile import --claude-md PATH" />
							</div>
						</Fold>
					</>
				)}
			</main>
	);
}

/** A profile file's text, read from the machine in the pieces it serves. */
async function readFile(dine: Dine, machine: MachineInfo, sha256: string, size: number): Promise<string> {
	const out = new Uint8Array(size);
	let at = 0;
	while (at < size) {
		const r = await dine.request(machine, { op: "profile_blob", sha256, offset: at });
		if (r.result !== "profile_blob") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
		const piece = Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0));
		if (piece.length === 0) break;
		out.set(piece, at);
		at += piece.length;
	}
	return new TextDecoder().decode(out.subarray(0, at));
}

/** The skills, folded with a filter: a profile can hold a hundred of them. */
function Skills({ skills, busy, err, change, pick, shares, people, shareTo }: { skills: ReturnType<typeof groupFiles>["skills"]; busy: boolean; err: ComponentChildren; change: (at: "skills", ...c: ProfileChange[]) => Promise<boolean>; pick: Pick; shares: ProfileShare[] | undefined; people: string[]; shareTo: (...c: ProfileChange[]) => Promise<boolean> }) {
	const { shown, field } = useFilter(skills, (s) => `${s.name} ${s.agent}`, "Skills");
	return (
		<Fold title="Skills" icon={<Icon.skill size={16} />} count={skills.length} defaultOpen={skills.length <= LONG}>
			{err}
			{skills.length === 0 ? (
				<div class="panel empty-panel">
					<Icon.skill size={20} />
					<p class="hint">No skills yet. Import them from a machine where you use them, below.</p>
				</div>
			) : (
				<>
					{field}
					<SettingsRows label="Skills">
						{shown.map((s) => (
							<SettingsRow
								key={s.root}
								mark={
									<span class="cred-icon">
										<Icon.skill size={18} />
									</span>
								}
								title={s.name}
								actions={
									<>
										<ItemPick item={{ kind: "skill", name: s.name }} name={`the ${s.name} skill`} pick={pick} shares={shares} people={people} busy={busy} change={shareTo} />
									<ConfirmButton class="btn-quiet" disabled={busy} label={`Remove the ${s.name} skill for ${s.agent}`} title="Removes it from your agents" confirm="Remove?" onConfirm={() => void change("skills", ...s.files.map((path): ProfileChange => ({ change: "remove_file", path })))} icon={Icon.trash}>
										Remove
									</ConfirmButton>
									</>
								}
							>
								<span class="row-sub">
									{s.agent}, {s.files.length === 1 ? "1 file" : `${s.files.length} files`}
								</span>
							</SettingsRow>
						))}
					</SettingsRows>
				</>
			)}
		</Fold>
	);
}

/** One file's text. It is a form, so the page's Back asks before dropping unsaved text. */
function Editor(props: { maxFile?: number; path: string; agent: string; initial: string; exists: boolean; busy: boolean; error: string | null; onSave: (body: string) => void; onDelete: () => void }) {
	const [body, setBody] = useState(props.initial);
	const size = new TextEncoder().encode(body).length;
	const name = props.path.split("/").pop();
	const dirty = body !== props.initial;
	const over = props.maxFile !== undefined && size > props.maxFile;
	return (
		<form
			class="screen keep-bar"
			onSubmit={(e) => {
				e.preventDefault();
				props.onSave(body);
			}}
		>
			<HeaderSub>
				<span class="page-bar-note">{props.agent || `~/${props.path}`}</span>
			</HeaderSub>
			<main class="content editor-screen">
				{props.error && (
					<p class="error-text" role="alert">
						{props.error}
					</p>
				)}
				<textarea class="textarea mono editor" aria-label={`Contents of ${name}`} value={body} onInput={(e) => setBody(e.currentTarget.value)} spellcheck={false} autoCapitalize="off" placeholder={`What every ${props.agent || "agent"} should know, in Markdown.`} />
				<p class={`hint${over ? " error-text" : ""}`}>
					<span class="mono">~/{props.path}</span>, {sizeText(size)}
					{props.maxFile !== undefined && ` of ${sizeText(props.maxFile)}`}
				</p>
			</main>
			<div class="actionbar always editor-actions">
				{props.exists && (
					<ConfirmButton class="btn-quiet btn-large" disabled={props.busy} label={`Delete ${name}`} confirm="Delete from every agent?" onConfirm={props.onDelete} icon={Icon.trash}>
						Delete
					</ConfirmButton>
				)}
				<Button type="submit" class="btn-primary btn-large" disabled={props.busy || over || (!dirty && props.exists)} busy={props.busy} icon={Icon.save}>
					{props.busy ? "Saving…" : "Save"}
				</Button>
			</div>
		</form>
	);
}

/** A profile change in the words of its toast. */
/** The change that shares `item` with `v`, or stops sharing it. */
function shareChange(item: ShareItem, v: ShareWith[]): ProfileChange {
	return v.length === 0 ? { change: "unshare", item } : { change: "share", item, ...toProfileShare(v) };
}

/** What others share with this person: read here, used in their sandboxes. */
function SharedWithYou({ items }: { items: SharedWithMe[] }) {
	return (
		<Fold title="Shared with you" icon={<Icon.users size={16} />} count={items.length}>
			{items.length === 0 ? (
				<div class="panel empty-panel">
					<Icon.users size={20} />
					<p class="hint">Nothing yet. When someone shares a skill or their profile with you, it shows here and your agents get it.</p>
				</div>
			) : (
				<SettingsRows label="Shared with you">
					{items.map((x) => {
						const n = Object.keys(x.files).length;
						return (
							<SettingsRow
								key={`${x.owner}:${x.item.kind === "skill" ? x.item.name : x.item.kind === "file" ? x.item.path : ""}`}
								mark={
									<span class="cred-icon">
										{x.item.kind === "skill" ? <Icon.skill size={18} /> : x.item.kind === "file" ? <Icon.file size={18} /> : <Icon.users size={18} />}
									</span>
								}
								title={x.item.kind === "skill" ? x.item.name : x.item.kind === "file" ? `~/${x.item.path}` : `${x.owner}'s profile`}
							>
								<span class="row-sub">
									From {x.owner}, {x.edit ? "you can edit it" : "read-only"}, {n === 1 ? "1 file" : `${n} files`}
								</span>
								{Object.entries(x.placed ?? {}).map(([path, at]) => {
									const line = placedLine(path, at);
									return line && (
										<span key={path} class="row-sub shared-placed">
											{line}
										</span>
									);
								})}
							</SettingsRow>
						);
					})}
				</SettingsRows>
			)}
		</Fold>
	);
}

function saidProfile(c: ProfileChange | undefined): string {
	if (!c) return "Saved";
	if (c.change === "share") return "Shared";
	if (c.change === "unshare") return "No longer shared";
	if (c.change === "git") return "Agents now commit as " + c.name;
	if (c.change === "set_identity") return "Agents you start now commit as " + c.name;
	if (c.change === "remove_identity") return "Removed your own git identity";
	if (c.change === "learn") return c.on ? "Agents now share what they learn" : "What agents learn stays in their sandbox";
	if (c.change === "put_files") return `Saved ${Object.keys(c.files)[0]?.split("/").pop() ?? "the file"}`;
	return "Removed from your agents";
}

/** The network new agents get unless their starter picks one: the person's own (or, for the owner and devices, everyone's). */
function NetworkDefault({ profile, me, busy, err, onSave }: { profile: ProfileData; me: ReturnType<typeof useMe>; busy: boolean; err: ComponentChildren; onSave: (n: Network | null) => Promise<void> }) {
	const subject = me?.email ?? "owner";
	const own = profile.networks?.[subject] ?? null;
	const now = defaultNetwork(profile, me?.email ?? null);
	const net = useNetworkDraft(now);
	const viewer = me?.role === "viewer";
	const everyone = subject === "owner";
	return (
		<div class="panel">
			<NetworkField idPrefix="def-net" form={net.form} onChange={net.set} credHosts={[]} credWhere="the credentials each agent gets" disabled={busy || viewer || me === null} />
			{err}
			<div class="panel-actions">
				<p class="hint">
					{viewer
						? "Viewers do not start agents, so they have no default."
						: everyone
							? "Agents started from this device or with `dine new` on a machine get this unless they pick another, and so does anyone without a default of their own."
							: own
								? "Your agents and schedules get this unless you pick another when you start one."
								: "You have no default of your own yet, so yours get the fleet's (set with `dine net default`), shown here. Save to keep your own."}
				</p>
				{own && !viewer && (
					<Button type="button" disabled={busy} onClick={() => void onSave(null)} icon={Icon.refresh}>
						{everyone ? "Back to open" : "Use the fleet's"}
					</Button>
				)}
				{!viewer && (
					<Button class="btn-primary" type="button" disabled={busy || !net.changed} onClick={() => void onSave(net.network)} icon={Icon.save}>
						Save
					</Button>
				)}
			</div>
		</div>
	);
}
