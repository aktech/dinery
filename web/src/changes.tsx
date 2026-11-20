// What the agents in a sandbox changed: per project, where the branch stands
// against its remote, the uncommitted files with their diffs, and recent
// commits. Refreshes every 5 seconds while open, in place.

import "./changes.css";
import { Fragment } from "preact";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { lineIndex, type Row } from "./model";
import type { FileStatus, ProjectChanges } from "./types";
import { ago, groupFiles, parseDiff, plural, pushState, sentence, splitPath, splitIndent, type CodeRow, type DiffRow, type ParsedDiff, type PushState } from "./changes-view";
import { Combobox, type Option } from "./combobox";
import { Button, Command, Glyph, Icon, LineBadge, typing } from "./ui";
import { HeaderActions, HeaderSub } from "./page-header";
import { goTo } from "./link";

type File = ProjectChanges["files"][number];

const LETTER: Record<FileStatus, string> = { modified: "M", added: "A", deleted: "D", renamed: "R", untracked: "U", conflicted: "!" };
const WORD: Record<FileStatus, string> = { modified: "Modified", added: "Added", deleted: "Deleted", renamed: "Renamed", untracked: "New", conflicted: "Conflict" };

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const total = (files: File[], k: "added" | "removed") => files.reduce((n, f) => n + (f[k] ?? 0), 0);

/** Files of a project in reading order: the order the overview lists them. */
const ordered = (p: ProjectChanges) => groupFiles(p.files).flatMap((g) => g.files);

/** The overview, or with `open` one file's diff: each has its own address. */
export function Changes({ dine, row, open }: { dine: Dine; row: Row; open: { project: string; path: string } | null }) {
	const [projects, setProjects] = useState<ProjectChanges[] | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [loadedAt, setLoadedAt] = useState(0);
	const [spinning, setSpinning] = useState(false);
	const diffs = useRef(new Map<string, string>()).current;
	const scrollY = useRef(0);
	const ws = row.workspace.id;
	const line = lineIndex(dine, row.machine.id);

	const load = () =>
		dine
			.request(row.machine, { op: "changes", workspace: ws })
			.then((r) => {
				if (r.result !== "changes") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
				setProjects(r.projects);
				setLoadedAt(Date.now() / 1000);
				setError(null);
			})
			.catch((e) => setError(message(e)));

	const refresh = () => {
		setSpinning(true);
		void load().finally(() => setTimeout(() => setSpinning(false), 400));
	};

	useEffect(() => {
		void load();
		const t = setInterval(() => document.visibilityState === "visible" && void load(), 5000);
		return () => clearInterval(t);
	}, [ws]);

	// Back from a diff lands where the list was left.
	useLayoutEffect(() => {
		if (!open) window.scrollTo(0, scrollY.current);
	}, [!open]);

	const show = (project: string, path: string) => {
		scrollY.current = window.scrollY;
		goTo({ name: "changes", machine: row.machine.id, agent: row.agent.id, project, file: path });
	};

	const openProject = open && projects?.find((p) => p.name === open.project);
	if (open)
		return (
			<DiffView
				fetch={(path) =>
					dine.request(row.machine, { op: "diff", workspace: ws, project: open.project, path }).then((r) => {
						if (r.result !== "diff") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
						return r.text;
					})
				}
				cache={diffs}
				project={open.project}
				files={openProject ? ordered(openProject) : []}
				path={open.path}
				onPick={(path) => show(open.project, path)}
			/>
		);

	return (
		<div class="screen ch-screen">
			<HeaderSub>
				<span class="ch-topsub">
					{projects && !error && (
						<span class="ch-live" title="Refreshes every 5 seconds">
							Live
						</span>
					)}
					<LineBadge name={row.machine.name} line={line} os={dine.states.get(row.machine.id)?.os} />
				</span>
			</HeaderSub>
			<HeaderActions>
				<button class={`icon-btn ch-refresh${spinning ? " spinning" : ""}`} aria-label="Refresh" onClick={refresh}>
					<Icon.refresh />
				</button>
			</HeaderActions>
			<main class="content ch-content">
				{error && projects && (
					<p class="ch-stale" role="status">
						<Icon.alert size={16} />
						<span>
							Could not refresh. {sentence(error)} Showing what was read {ago(loadedAt)}.
						</span>
					</p>
				)}
				{error && !projects && (
					<State tone="danger" icon={<Icon.alert size={22} />} title="Could not read the changes" text={sentence(error)}>
						<Button class="btn-primary" onClick={refresh} icon={Icon.refresh}>
							Try again
						</Button>
					</State>
				)}
				{!projects && !error && <OverviewSkeleton />}
				{projects?.length === 0 && (
					<State
						tone="empty"
						icon={<Icon.branch size={22} />}
						title="No git projects here"
						text="Changes follows git. The projects in this sandbox are not git repositories, so there is nothing to compare."
					/>
				)}
				{projects?.map((p) => <Project key={p.name} p={p} line={line} onOpen={(path) => show(p.name, path)} />)}
			</main>
		</div>
	);
}

function State({ icon, title, text, tone, children }: { icon: preact.ComponentChildren; title: string; text: string; tone?: "danger" | "empty"; children?: preact.ComponentChildren }) {
	return (
		<div class={`ch-state${tone ? ` ${tone}` : ""}`}>
			<span class="ch-state-icon">{icon}</span>
			<h2>{title}</h2>
			<p>{text}</p>
			{children}
		</div>
	);
}

function OverviewSkeleton() {
	return (
		<div class="ch-skeleton" role="status" aria-label="Loading changes">
			<span class="ch-skel" style="width: 46%; height: 28px" />
			<span class="ch-skel" style="width: 64%; height: 22px" />
			<span class="ch-skel card" style="height: 92px" />
			<span class="ch-skel" style="width: 30%; height: 16px; margin-top: 12px" />
			<span class="ch-skel-list">
				{[0, 1, 2, 3].map((i) => (
					<span key={i} class="ch-skel-row">
						<span class="ch-skel" style="width: 22px; height: 22px" />
						<span class="ch-skel" style={`width: ${[58, 40, 66, 48][i]}%; height: 14px`} />
						<span class="ch-skel" style="width: 56px; height: 14px; margin-left: auto" />
					</span>
				))}
			</span>
			<span class="ch-skel" style="width: 24%; height: 16px; margin-top: 12px" />
			<span class="ch-skel card" style="height: 180px" />
		</div>
	);
}

function Project({ p, line, onOpen }: { p: ProjectChanges; line: number; onOpen: (path: string) => void }) {
	const push = pushState(p);
	const groups = groupFiles(p.files);
	// Folded folders, kept across refreshes.
	const [closed, setClosed] = useState(new Set<string>());
	const toggle = (dir: string) =>
		setClosed((c) => {
			const n = new Set(c);
			if (!n.delete(dir)) n.add(dir);
			return n;
		});
	return (
		<section class="ch-project" data-project={p.name}>
			<header class="ch-head">
				<h2 class="head-with-icon">
					<Icon.repo size={20} />
					{p.name}
				</h2>
				<div class="ch-refs">
					{p.branch ? (
						<span class="ch-branch">
							<Icon.branch size={14} />
							{p.branch}
						</span>
					) : (
						<span class="ch-branch detached">
							<Icon.branch size={14} />
							{p.commits[0] ? p.commits[0].hash.slice(0, 7) : "no branch"}
						</span>
					)}
					{p.upstream && (
						<span class="ch-upstream">
							<Arrow dir="right" />
							{p.upstream}
						</span>
					)}
				</div>
			</header>

			<Sync p={p} push={push} />

			<div class="ch-block">
				<div class="ch-block-head">
					<h3 class="head-with-icon">
						<Icon.pencil size={16} />
						Uncommitted
					</h3>
					{p.files.length > 0 && (
						<span class="ch-block-meta">
							{plural(p.files.length, "file", "files")}
							{p.more_files ? "+" : ""}
							<Stat added={total(p.files, "added")} removed={total(p.files, "removed")} bar />
						</span>
					)}
				</div>
				{p.files.length === 0 ? (
					<div class="ch-clean">
						<span class="ch-clean-icon">
							<Icon.check size={16} />
						</span>
						<span>
							<strong>Working tree clean</strong>
							<span>Every change is in a commit.</span>
						</span>
					</div>
				) : (
					groups.map((g) => {
						const folder = g.title !== null && g.title !== "Conflicts";
						const shut = folder && closed.has(g.title!);
						return (
							<div class={`ch-group${shut ? " shut" : ""}`} key={g.title ?? "all"}>
								{g.title === "Conflicts" && (
									<h4 class="ch-group-title conflict">
										<Glyph tone="needs" />
										<span class="ch-group-name">Conflicts</span>
										<span class="ch-group-count">{g.files.length}</span>
									</h4>
								)}
								{folder && (
									<h4 class="ch-group-title">
										<button class="ch-fold" aria-expanded={!shut} onClick={() => toggle(g.title!)}>
											<span class="ch-fold-chev" aria-hidden="true">
												<Icon.chevron size={14} />
											</span>
											<span class="ch-group-name">{g.title === "" ? "Top level" : g.title}</span>
											<span class="ch-group-count">{g.files.length}</span>
											{shut && <Stat added={total(g.files, "added")} removed={total(g.files, "removed")} />}
										</button>
									</h4>
								)}
								{!shut && (
									<ul class="ch-files">
										{g.files.map((f, i) => (
											<FileRow key={f.path} f={f} i={i} showDir={!folder} onOpen={() => onOpen(f.path)} />
										))}
									</ul>
								)}
							</div>
						);
					})
				)}
				{p.more_files && <p class="ch-foot">Only the first 500 changed files are listed.</p>}
			</div>

			{p.commits.length > 0 && <Commits p={p} line={line} />}
		</section>
	);
}

function Sync({ p, push }: { p: ProjectChanges; push: PushState }) {
	return (
		<div class={`ch-sync ${push.tone}`}>
			<div class="ch-sync-top">
				<span class="ch-sync-icon" aria-hidden="true">
					{push.tone === "needs" ? <Glyph tone="needs" /> : push.tone === "ok" ? <Icon.check size={16} /> : push.tone === "info" ? <Arrow dir="down" /> : p.branch && p.upstream ? <Arrow dir="up" /> : <Icon.alert size={16} />}
				</span>
				<div class="ch-sync-text">
					<strong>{push.title}</strong>
					<span>{push.detail}</span>
				</div>
				{p.upstream && (
					<div class="ch-ab" role="img" aria-label={`${p.ahead} to push, ${p.behind} to pull`}>
						<span class={p.ahead > 0 ? "on" : ""}>
							<Arrow dir="up" />
							{p.ahead}
						</span>
						<span class={p.behind > 0 ? "on" : ""}>
							<Arrow dir="down" />
							{p.behind}
						</span>
					</div>
				)}
			</div>
			{push.command && <Command text={push.command} />}
		</div>
	);
}

function FileRow({ f, i, showDir, onOpen }: { f: File; i: number; showDir: boolean; onOpen: () => void }) {
	const [dir, base] = splitPath(f.path);
	const lines = f.added === null ? "binary" : [f.added && `${f.added} added`, f.removed && `${f.removed} removed`].filter(Boolean).join(", ") || "no lines changed";
	const sub = f.status === "conflicted" ? "Unresolved conflict" : f.from ? `from ${f.from}` : showDir && dir ? dir.slice(0, -1) : null;
	return (
		<li style={`--i: ${Math.min(i, 12)}`}>
			<button class={`ch-file ${f.status}`} data-file={f.path} onClick={onOpen} aria-label={`${WORD[f.status]} ${f.path}, ${lines}, show the diff`}>
				<span class={`ch-glyph ${f.status}`} title={WORD[f.status]} aria-hidden="true">
					{f.status === "conflicted" ? <Glyph tone="needs" /> : LETTER[f.status]}
				</span>
				<span class="ch-file-name">
					<span class="ch-base">{base}</span>
					{sub && <span class={`ch-sub${f.status === "conflicted" ? " conflict" : ""}`}>{sub}</span>}
				</span>
				<Stat added={f.added} removed={f.removed} bar />
				<span class="ch-chev" aria-hidden="true">
					<Icon.chevron size={16} />
				</span>
			</button>
		</li>
	);
}

/** Lines added and removed, with a five-block bar of their proportion. */
function Stat({ added, removed, bar }: { added: number | null; removed: number | null; bar?: boolean }) {
	if (added === null) return <span class="ch-stat bin">binary</span>;
	const r = removed ?? 0;
	const all = added + r;
	const green = all === 0 ? 0 : Math.round((added / all) * 5);
	return (
		<span class="ch-stat">
			{added > 0 && <span class="plus">+{added}</span>}
			{r > 0 && <span class="minus">-{r}</span>}
			{all === 0 && <span class="zero">0</span>}
			{bar && (
				<span class="ch-bar" aria-hidden="true">
					{[0, 1, 2, 3, 4].map((k) => (
						<i key={k} class={all === 0 ? "" : k < green ? "a" : "r"} />
					))}
				</span>
			)}
		</span>
	);
}

function Commits({ p, line }: { p: ProjectChanges; line: number }) {
	const unpushed = p.commits.filter((c) => !c.pushed).length;
	const firstPushed = p.commits.findIndex((c) => c.pushed);
	const now = Date.now() / 1000;
	return (
		<div class="ch-block">
			<div class="ch-block-head">
				<h3 class="head-with-icon">
					<Icon.branch size={16} />
					Commits
				</h3>
				<span class="ch-block-meta">{unpushed === 0 ? "All pushed" : unpushed === p.commits.length && !p.upstream ? "None pushed" : `${unpushed} not pushed`}</span>
			</div>
			<ol class={`ch-commits line-${line}${p.branch ? "" : " detached"}`}>
				{p.upstream && p.behind > 0 && (
					<li class="ch-incoming">
						<span class="ch-rail" aria-hidden="true">
							<i />
						</span>
						<span>
							{plural(p.behind, "commit", "commits")} on {p.upstream} not here yet
						</span>
					</li>
				)}
				{p.commits.map((k, i) => (
					<Fragment key={k.hash}>
						{p.upstream && i === firstPushed && (
							<li class="ch-remote">
								<span class="ch-rail" aria-hidden="true" />
								<span class="ch-remote-tag">
									<Icon.globe size={13} />
									{p.upstream}
								</span>
							</li>
						)}
						<li class={`ch-commit ${k.pushed ? "pushed" : "local"}`}>
							<span class="ch-rail" aria-hidden="true">
								<i />
							</span>
							<div class="ch-commit-body">
								<span class="ch-subject">{k.subject}</span>
								<span class="ch-commit-meta">
									<code>{k.hash.slice(0, 7)}</code>
									<span class="ch-author">{k.author}</span>
									<time dateTime={new Date(k.time * 1000).toISOString()}>{ago(k.time, now)}</time>
								</span>
							</div>
							{!k.pushed && <span class="ch-sr">Not pushed</span>}
						</li>
					</Fragment>
				))}
			</ol>
		</div>
	);
}

function Arrow({ dir }: { dir: "up" | "down" | "right" }) {
	const d = { up: "M12 19V5M6 11l6-6 6 6", down: "M12 5v14M6 13l6 6 6-6", right: "M5 12h14M13 6l6 6-6 6" }[dir];
	return (
		<svg class="ch-arrow" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
			<path d={d} />
		</svg>
	);
}

/* ---------- One file's diff ---------- */

/** Rows rendered at first, and added each time the reader nears the end. */
const CHUNK = 400;

function readWrap(): boolean {
	try {
		const v = localStorage.getItem("dine.diff.wrap");
		if (v !== null) return v === "1";
	} catch {}
	return !matchMedia("(min-width: 720px)").matches;
}

function DiffView({
	fetch,
	cache,
	project,
	files,
	path,
	onPick,
}: {
	fetch: (path: string) => Promise<string>;
	cache: Map<string, string>;
	project: string;
	files: File[];
	path: string;
	onPick: (path: string) => void;
}) {
	const idx = files.findIndex((f) => f.path === path);
	const file = files[idx] as File | undefined;
	const ck = (p: string) => `${project}\0${p}`;
	const [text, setText] = useState<string | null>(cache.get(ck(path)) ?? null);
	const [shown, setShown] = useState(path);
	const [error, setError] = useState<string | null>(null);
	const [attempt, setAttempt] = useState(0);
	const [wrap, setWrap] = useState(readWrap);
	const [limit, setLimit] = useState(CHUNK);
	const end = useRef<HTMLDivElement>(null);

	useEffect(() => {
		let live = true;
		setError(null);
		setLimit(CHUNK);
		const cached = cache.get(ck(path));
		if (cached !== undefined) {
			setText(cached);
			setShown(path);
		}
		window.scrollTo(0, 0);
		fetch(path)
			.then((t) => {
				cache.set(ck(path), t);
				if (!live) return;
				setText(t);
				setShown(path);
				// The next file is likely next: have it ready.
				const next = files[idx + 1];
				if (next && !cache.has(ck(next.path))) fetch(next.path).then((n) => cache.set(ck(next.path), n), () => {});
			})
			.catch((e) => {
				if (live && cached === undefined) setError(message(e));
			});
		return () => {
			live = false;
		};
	}, [path, attempt]);

	const go = (d: number) => {
		const f = files[idx + d];
		if (f) onPick(f.path);
	};

	useEffect(() => {
		const key = (e: KeyboardEvent) => {
			if (e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
			if (e.key === "j" || e.key === "]") go(1);
			else if (e.key === "k" || e.key === "[") go(-1);
			else if (e.key === "w") toggleWrap();
		};
		window.addEventListener("keydown", key);
		return () => window.removeEventListener("keydown", key);
	});

	const toggleWrap = () => {
		const v = !wrap;
		setWrap(v);
		try {
			localStorage.setItem("dine.diff.wrap", v ? "1" : "0");
		} catch {}
	};

	const stale = shown !== path;
	const parsed = useMemo(() => (text === null ? null : parseDiff(text)), [text]);

	useEffect(() => {
		const el = end.current;
		if (!el) return;
		const io = new IntersectionObserver((es) => es[0].isIntersecting && setLimit((l) => l + CHUNK), { rootMargin: "1500px" });
		io.observe(el);
		return () => io.disconnect();
	}, [parsed, limit]);

	const [dir, base] = splitPath(path);
	const status = file?.status;
	return (
		<div class="screen ch-diff-screen">
			<HeaderSub>
				<span class="ch-diff-sub">
					{status && (
						<span class={`ch-pill ${status}`}>
							{status === "conflicted" && <Glyph tone="needs" />}
							{WORD[status]}
						</span>
					)}
					<span class="ch-diff-dir">
						{project}/{dir}
					</span>
				</span>
			</HeaderSub>
			<HeaderActions>
				<button class={`icon-btn ch-wrap-btn${wrap ? " on" : ""}`} aria-pressed={wrap} aria-label="Wrap long lines" title="Wrap long lines (w)" onClick={toggleWrap}>
					<WrapIcon />
				</button>
			</HeaderActions>
			<div class={`ch-diff-layout${files.length > 1 ? " has-side" : ""}`}>
				{files.length > 1 && (
					<nav class="ch-side" aria-label="Changed files">
						<ul>
							{files.map((f) => {
								const [d, b] = splitPath(f.path);
								return (
									<li key={f.path}>
										<button class={`ch-side-file${f.path === path ? " current" : ""}`} aria-current={f.path === path ? "true" : undefined} onClick={() => onPick(f.path)}>
											<span class={`ch-glyph ${f.status}`} aria-hidden="true">
												{f.status === "conflicted" ? <Glyph tone="needs" /> : LETTER[f.status]}
											</span>
											<span class="ch-file-name">
												<span class="ch-base">{b}</span>
												{d && <span class="ch-sub">{d.slice(0, -1)}</span>}
											</span>
										</button>
									</li>
								);
							})}
						</ul>
					</nav>
				)}
				<main class={`ch-diff-main${stale ? " stale" : ""}`}>
					{parsed && !stale && <Notices parsed={parsed} file={file} />}
					{error && (
						<State tone="danger" icon={<Icon.alert size={22} />} title="Could not load this diff" text={error}>
							<Button class="btn-primary" onClick={() => setAttempt((a) => a + 1)}>
								Try again
							</Button>
						</State>
					)}
					{!error && text === null && <DiffSkeleton />}
					{!error && parsed && parsed.rows.length === 0 && <NoLines parsed={parsed} file={stale ? undefined : file} />}
					{!error && parsed && parsed.rows.length > 0 && (
						<div key={shown} class={`ch-code ${wrap ? "wrap" : "scroll"}`} style={`--d: ${digits(parsed)}`} role="region" aria-label={`Diff of ${shown}`}>
							{parsed.rows.slice(0, limit).map((r, i) => (
								<Line key={i} r={r} />
							))}
							{limit < parsed.rows.length && (
								<div ref={end} class="ch-more-rows">
									{plural(parsed.rows.length - limit, "more line", "more lines")}
								</div>
							)}
						</div>
					)}
					{parsed && !stale && parsed.cut && limit >= parsed.rows.length && (
						<div class="ch-cut">
							<Icon.alert size={16} />
							<span>
								<strong>The rest of this diff is not shown.</strong> It is over 256 KB. Read the whole file in the terminal.
							</span>
						</div>
					)}
				</main>
			</div>
			{files.length > 1 && idx >= 0 && (
				<nav class="ch-switch" aria-label="Move between files">
					<button class="ch-sw-btn" disabled={idx === 0} onClick={() => go(-1)} aria-label="Previous file">
						<Chevron up />
					</button>
					<Combobox class="ch-sw-mid" label="Jump to a file" searchPlaceholder="Search changed files" value={path} options={fileOptions(files)} onChange={onPick}>
						<span class="ch-sw-count">
							{idx + 1} of {files.length}
						</span>
						<span class="ch-sw-name">{base}</span>
					</Combobox>
					<button class="ch-sw-btn" disabled={idx === files.length - 1} onClick={() => go(1)} aria-label="Next file">
						<Chevron />
					</button>
				</nav>
			)}
		</div>
	);
}

/** The changed files as the file switcher lists them: name, folder, and how it changed, in the order the Changes screen groups them. */
function fileOptions(files: File[]): Option[] {
	return groupFiles(files).flatMap((g) =>
		g.files.map((f) => {
			const [dir, name] = splitPath(f.path);
			return { value: f.path, label: name, detail: dir || undefined, meta: f.status, group: g.title ?? undefined };
		}),
	);
}

/** How many digits the widest line number needs, so the gutter fits it exactly. */
export function digits(d: ParsedDiff): number {
	let max = 1;
	for (const r of d.rows) if (r.kind !== "note") max = Math.max(max, r.old ?? 0, r.new ?? 0);
	return String(max).length;
}

function Notices({ parsed, file }: { parsed: ParsedDiff; file?: File }) {
	const notes = [];
	if (parsed.conflicts > 0)
		notes.push(
			<div class="ch-notice conflict" key="c">
				<Glyph tone="needs" />
				<span>
					<strong>{plural(parsed.conflicts, "conflict", "conflicts")} left in this file.</strong> Ask the agent to resolve {parsed.conflicts === 1 ? "it" : "them"}, or edit the file in the terminal.
				</span>
			</div>,
		);
	if (parsed.cut)
		notes.push(
			<div class="ch-notice" key="cut">
				<Icon.alert size={16} />
				<span>Only the first 256 KB of this diff is shown. Read the whole file in the terminal.</span>
			</div>,
		);
	const from = parsed.renamed?.from ?? file?.from;
	if (from && parsed.rows.length > 0)
		notes.push(
			<div class="ch-notice" key="r">
				<Arrow dir="right" />
				<span>
					Renamed from <code>{from}</code>
					{parsed.renamed && parsed.renamed.similarity < 100 ? `, ${parsed.renamed.similarity}% the same` : ""}
				</span>
			</div>,
		);
	if (parsed.mode && parsed.rows.length > 0)
		notes.push(
			<div class="ch-notice" key="m">
				<span>
					Mode changed from <code>{parsed.mode.from}</code> to <code>{parsed.mode.to}</code>
				</span>
			</div>,
		);
	return notes.length ? <div class="ch-notices">{notes}</div> : null;
}

/** A change git shows without lines: binary, a pure rename or a mode change. */
function NoLines({ parsed, file }: { parsed: ParsedDiff; file?: File }) {
	if (parsed.binary || file?.added === null)
		return <State icon={<FileIcon />} title="Binary file" text={`${WORD[file?.status ?? "modified"]}. Its content cannot be shown as lines of text.`} />;
	if (parsed.renamed) return <State icon={<Arrow dir="right" />} title="Renamed, content unchanged" text={`From ${parsed.renamed.from} to ${parsed.renamed.to}.`} />;
	if (parsed.mode) return <State icon={<FileIcon />} title="Permissions changed" text={`File mode ${parsed.mode.from} became ${parsed.mode.to}; no lines changed.`} />;
	return <State icon={<FileIcon />} title="No line changes" text="git lists this file as changed, but no lines differ." />;
}

export function Line({ r }: { r: DiffRow }) {
	// A hunk at the very top with no enclosing name says nothing a reader needs.
	if (r.kind === "hunk" && r.skipped === 0 && !r.context) return null;
	if (r.kind === "hunk")
		return (
			<div class="ch-hunk">
				<span class="ch-hunk-in">
					<Unfold />
					{r.skipped > 0 && <span class="ch-skipped">{plural(r.skipped, "line", "lines")} hidden</span>}
					{r.context && <code>{r.context}</code>}
				</span>
			</div>
		);
	if (r.kind === "note")
		return (
			<div class="ch-ln note">
				<span class="ch-gut" />
				<span class="ch-txt">{r.text}</span>
			</div>
		);
	return (
		<div class={`ch-ln ${r.kind}${r.conflict ? " conflict" : ""}`}>
			<span class="ch-gut">
				<span class="o">{r.old ?? ""}</span>
				<span class="n">{r.new ?? ""}</span>
				<span class="s">{r.kind === "add" ? "+" : r.kind === "del" ? "-" : ""}</span>
			</span>
			<Code r={r} />
		</div>
	);
}

/** The text of a line: its indentation, then the rest, which wraps hanging under itself. */
function Code({ r }: { r: CodeRow }) {
	const [indent, rest] = splitIndent(r);
	return (
		<span class="ch-txt">
			{indent && <span class="ch-indent">{indent}</span>}
			<span class="ch-rest">{rest.length ? rest.map((s, i) => (s.changed ? <mark key={i}>{breakable(s.text)}</mark> : breakable(s.text))) : "\u200b"}</span>
		</span>
	);
}

/** Long code wraps after punctuation, like ".", "(" and ",", before it breaks inside a name. */
function breakable(text: string) {
	const parts = text.split(/(?<=[.,(\/:])/);
	return parts.length === 1 ? text : parts.map((p, i) => (i ? [<wbr key={i} />, p] : p));
}

function DiffSkeleton() {
	const widths = [62, 48, 80, 35, 70, 55, 90, 40, 66, 30, 75, 52];
	return (
		<div class="ch-code-skel" role="status" aria-label="Loading the diff">
			{widths.map((w, i) => (
				<span key={i} class="ch-skel" style={`width: ${w}%; animation-delay: ${i * 40}ms`} />
			))}
		</div>
	);
}

const icon = (path: preact.ComponentChildren, size = 20) => (
	<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
		{path}
	</svg>
);
const WrapIcon = () => icon(<path d="M4 6h16M4 12h13a3 3 0 0 1 0 6h-4M15 16l-2 2 2 2M4 18h5" />);
const FileIcon = () => icon(<path d="M7 3h7l5 5v13H7zM14 3v5h5" />, 22);
const Unfold = () => icon(<path d="M8 9l4-4 4 4M8 15l4 4 4-4" />, 14);
const Chevron = ({ up }: { up?: boolean }) => icon(<path d={up ? "M6 15l6-6 6 6" : "M6 9l6 6 6-6"} />);
