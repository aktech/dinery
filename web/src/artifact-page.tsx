// Documents agents published (`dine artifact publish`): each on its own page
// laid out like a run's (its facts, then the document formatted), and lists
// of them on Artifacts, a workflow, a run, the sidebar and an agent's header.
// A Markdown document is rendered here with raw HTML off (markdown.ts); an
// HTML one comes already sanitised by the machine that keeps it. Images (an
// image document, a document's own) are only ever shown in an <img>
// (artifact-files.ts).

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { copyText, domFallback } from "./copy";
import { renderMarkdown } from "./markdown";
import { useDiagrams } from "./diagram-draw";
import { UntrustedLabel } from "./bare-view";
import { runDocument } from "./run-document";
import { saveFile } from "./save-file";
import { ownerZone, showTime } from "./schedules-view";
import { Button, Icon, toast } from "./ui";
import { ConfirmButton } from "./confirm";
import { goTo, Link } from "./link";
import { inPlainWords } from "./machine-error";
import { rows } from "./model";
import { useArtifacts } from "./artifacts-store";
import { artifactDays, downloadName, kindCounts, kindText, ofSandbox, readWhole, sizeText, type ArtifactKind, type ArtifactSort, type Kept } from "./artifacts-view";
import { FilterChip } from "./filter-chip";
import { Segmented } from "./segmented";
import { appBase, atBase, formatRoute } from "./route";
import { dataUrl, fileUrl, withFiles } from "./artifact-files";
import type { View } from "./view";
import "./run-page.css";
import "./artifacts-page.css";
import "./run-strip.css";

const when = (ms: number) => showTime(Math.floor(ms / 1000), ownerZone(), Math.floor(Date.now() / 1000));

/** The agent page of the sandbox that published `k`, while it is still there. */
function agentOf(dine: Dine, k: Kept): View | null {
	const all = rows(dine).filter((r) => r.machine.id === k.machine && r.workspace.id === k.artifact.workspace);
	const r = all.find((x) => x.agent.id === k.artifact.agent) ?? all[0];
	return r ? { name: "agent", machine: r.machine.id, agent: r.agent.id } : null;
}

/** The page of the run its sandbox was started for. */
function runOf(k: Kept): View | null {
	const run = k.artifact.run;
	if (!run) return null;
	const def = run.schedule.startsWith("agent:") ? run.schedule.slice("agent:".length) : null;
	return def ? { name: "workflow-run", id: def, run: run.run } : { name: "schedule-run", id: run.schedule, run: run.run };
}

export function ArtifactPage({ dine, id }: { dine: Dine; id: string }) {
	const { data, store } = useArtifacts(dine);
	const k = data.list.find((x) => x.artifact.id === id);
	const [body, setBody] = useState<{ id: string; text: string } | { id: string; error: string } | null>(null);
	useEffect(() => {
				const m = k && dine.states.get(k.machine);
		if (!k || !m || (body && body.id === id)) return;
		if (k.artifact.format === "image") return setBody({ id, text: "" });
		void readWhole((req) => dine.request(m.machine, req), id).then(
			(bytes) => setBody({ id, text: new TextDecoder().decode(bytes) }),
			(e) => setBody({ id, error: inPlainWords(e instanceof Error ? e.message : String(e), m.machine.name) }),
		);
	}, [k?.machine, id]);
	if (!k)
		return (
			<main class="content settings-page">
				{data.loaded ? (
					<div class="panel empty-panel">
						<Icon.file size={20} />
						<p class="hint">{data.error ?? "No such document: it was deleted, or its machine is not online."}</p>
					</div>
				) : (
					<span class="skeleton" style="height: 320px" />
				)}
			</main>
		);
	const a = k.artifact;
	const loaded = body?.id === id ? body : null;
	const text = loaded && "text" in loaded ? loaded.text : null;
	const facts: [string, string][] = [
		["Published", when(a.created_ms)],
		["Agent", a.agent_title],
				["Kind", kindText(a)],
		["Size", sizeText(a.size)],
		["Machine", dine.states.get(k.machine)?.machine.name ?? k.machine],
	];
		return <ArtifactView dine={dine} k={k} text={text} error={loaded && "error" in loaded ? loaded.error : null} facts={facts} agent={agentOf(dine, k)} run={runOf(k)} onDelete={() => store.remove(k).then(() => (toast(`Deleted ${a.title}`), goTo({ name: "artifacts" })), (e) => toast(e instanceof Error ? e.message : String(e), "bad"))} />;
}

/** Reads `path` of the document (null: an image document itself) as a data: address. */
async function inlined(dine: Dine, k: Kept, path: string | null, media: string): Promise<string> {
	const m = dine.states.get(k.machine);
	if (!m) throw new Error("Its machine is not online");
	return dataUrl(media, await readWhole((req) => dine.request(m.machine, req), k.artifact.id, path ?? undefined));
}

/** The images of `k` (its own files, and "" for an image document itself), as data: addresses. */
async function allInlined(dine: Dine, k: Kept): Promise<Map<string, string>> {
	const a = k.artifact;
	const out = new Map<string, string>();
	if (a.format === "image") out.set("", await inlined(dine, k, null, a.media ?? "image/png"));
	for (const f of a.files ?? []) out.set(f.path, await inlined(dine, k, f.path, f.media));
	return out;
}

/**
 * Where to show each image of `k` from: over the sign-in proxy's port, the
 * address its machine serves it at; over iroh, its bytes as a data: address,
 * read once. Null until they are known.
 */
function useImages(dine: Dine, k: Kept): Map<string, string> | null {
	const a = k.artifact;
	const base = dine.filesBase;
	const direct = useMemo(() => {
		if (!base) return null;
		const m = new Map((a.files ?? []).map((f) => [f.path, fileUrl(base, k.machine, a.id, f.path)]));
		if (a.format === "image") m.set("", fileUrl(base, k.machine, a.id, null));
		return m;
	}, [base, k.machine, a.id]);
	const [read, setRead] = useState<{ id: string; urls: Map<string, string> } | null>(null);
	useEffect(() => {
		if (direct || (read && read.id === a.id)) return;
		void allInlined(dine, k).then(
			(urls) => setRead({ id: a.id, urls }),
			() => setRead({ id: a.id, urls: new Map() }),
		);
	}, [direct, a.id]);
	return direct ?? (read?.id === a.id ? read.urls : null);
}

const NONE = new Map<string, string>();

function ArtifactView({ dine, k, text, error, facts, agent, run, onDelete }: { dine: Dine; k: Kept; text: string | null; error: string | null; facts: [string, string][]; agent: View | null; run: View | null; onDelete: () => void }) {
	const a = k.artifact;
	const images = useImages(dine, k);
	const rendered = useMemo(() => {
		if (text === null) return "";
		const files = images ?? NONE;
		if (a.format === "image") return "";
		return a.format === "html" ? withFiles(text, files) : renderMarkdown(text, { untrusted: a.untrusted, files });
	}, [text, a.format, a.untrusted, images]);
	const html = useDiagrams(rendered, a.format === "markdown");
	const image = a.format === "image" ? images?.get("") : undefined;
	// One file to keep: every image in it as data:, wherever the page shows them from.
	const download = async () => {
		try {
			const inline = dine.filesBase ? await allInlined(dine, k) : (images ?? NONE);
			let body = html;
			for (const [path, url] of images ?? NONE) {
				const data = inline.get(path);
				if (data) body = body.split(`src="${url.replace(/&/g, "&amp;")}"`).join(`src="${data}"`);
			}
			if (a.format === "image") body = `<p><img src="${inline.get("") ?? ""}" alt=""></p>`;
			saveFile(downloadName(a, "html"), runDocument({ title: a.title, facts, body }), "text/html");
		} catch (e) {
			toast(e instanceof Error ? e.message : String(e), "bad");
		}
	};
	const saveImage = async () => {
		try {
			const m = dine.states.get(k.machine);
			if (!m) throw new Error("Its machine is not online");
			const bytes = await readWhole((req) => dine.request(m.machine, req), a.id);
			saveFile(imageName(a), new Uint8Array(bytes), a.media ?? "application/octet-stream");
		} catch (e) {
			toast(e instanceof Error ? e.message : String(e), "bad");
		}
	};
	const copy = async () => {
		const ok = await copyText(text ?? "", { clipboard: navigator.clipboard, fallback: domFallback });
		toast(ok ? (a.format === "html" ? "Copied the HTML" : "Copied as Markdown") : "Could not copy", ok ? "ok" : "bad");
	};
	return (
		<main class="content run-page artifact-page">
			<header class="run-head">
				<h1>{a.title}</h1>
				{a.untrusted && <UntrustedLabel />}
				<dl class="run-facts">
					{facts.map(([key, v]) => (
						<div key={key}>
							<dt>{key}</dt>
							<dd>{v}</dd>
						</div>
					))}
					{(agent || run) && (
						<div>
							<dt>From</dt>
							<dd class="artifact-from">
								{run && <Link to={run}>Its run</Link>}
								{agent && <Link to={agent}>Open the agent</Link>}
							</dd>
						</div>
					)}
				</dl>
				<div class="run-actions" role="toolbar" aria-label="This document">
					{a.format === "image" && (
						<Button class="btn-quiet run-action" icon={Icon.download} aria-label="Download the image" title="Download the image" onClick={() => void saveImage()}>
							<span class="run-action-label">Download image</span>
						</Button>
					)}
					{text !== null && a.format !== "image" && (
						<>
							<Button class="btn-quiet run-action" icon={Icon.copy} aria-label={a.format === "html" ? "Copy HTML" : "Copy as Markdown"} title={a.format === "html" ? "Copy the HTML" : "Copy as Markdown"} onClick={() => void copy()}>
								<span class="run-action-label">{a.format === "html" ? "Copy HTML" : "Copy as Markdown"}</span>
							</Button>
							{a.format === "markdown" && (
								<Button class="btn-quiet run-action" icon={Icon.download} aria-label="Download .md" title="Download the Markdown" onClick={() => saveFile(downloadName(a, "md"), text, "text/markdown")}>
									<span class="run-action-label">Download .md</span>
								</Button>
							)}
							<Button class="btn-quiet run-action" icon={Icon.download} aria-label="Download .html" title="Download as one HTML file" onClick={() => void download()}>
								<span class="run-action-label">Download .html</span>
							</Button>
						</>
					)}
					<ConfirmButton class="btn-quiet run-action" label={`Delete ${a.title}`} title="Delete" confirm="Delete?" icon={Icon.trash} onConfirm={onDelete} />
				</div>
			</header>
						{error ? (
				<p class="run-error tone-bad">{error}</p>
			) : a.format === "image" ? (
				image ? (
					<figure class="artifact-image">
						<img src={image} alt={a.title} />
					</figure>
				) : (
					<span class="skeleton" style="height: 240px" />
				)
			) : text === null ? (
				<span class="skeleton" style="height: 240px" />
			) : (
				<article class={`run-answer artifact-body is-${a.format}`} dangerouslySetInnerHTML={{ __html: html }} />
			)}
		</main>
	);
}

/** Documents as a list, newest first, each leading to its page. */
export function ArtifactList({ list, empty }: { list: Kept[]; empty: string }) {
	if (!list.length) return <p class="hint">{empty}</p>;
	return (
		<div class="run-history">
			<ol>
				{list.map(({ artifact: a }) => (
					<li key={a.id} class="run-history-row">
						<Link to={{ name: "artifact", id: a.id }} class="run-history-main" label={`${a.title}, ${when(a.created_ms)}`}>
							<span class="run-history-icon" aria-hidden="true">
								<Icon.file size={18} />
							</span>
							<span class="run-history-text">
								<span class="run-history-line">
									<span class="run-history-when artifact-title">{a.title}</span>
								</span>
								<span class="run-history-preview">
									{a.agent_title} · {when(a.created_ms)} · {kindText(a)}, {sizeText(a.size)}
								</span>
								{a.untrusted && <UntrustedLabel />}
							</span>
						</Link>
					</li>
				))}
			</ol>
		</div>
	);
}

const BASE = appBase(import.meta.url);
const KINDS: { value: ArtifactKind; label: string }[] = [
	{ value: "all", label: "All" },
	{ value: "markdown", label: "Markdown" },
	{ value: "html", label: "HTML" },
	{ value: "image", label: "Images" },
];
const SORTS: { value: ArtifactSort; label: string }[] = [
	{ value: "newest", label: "Newest first" },
	{ value: "oldest", label: "Oldest first" },
	{ value: "name", label: "Name" },
	{ value: "size", label: "Largest first" },
];
const TILE: Record<Kept["artifact"]["format"], string> = { markdown: "MD", html: "HTML", image: "IMG" };

/** A row's time: the clock today, else the date and the clock. */
function published(ms: number, now: number): string {
	const d = new Date(ms);
	const clock = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
	return new Date(now).toDateString() === d.toDateString() ? clock : `${d.toLocaleDateString([], { day: "numeric", month: "short" })}, ${clock}`;
}

/** The document as its agent published it: the Markdown or HTML text, or the image's bytes. */
async function saveOriginal(dine: Dine, k: Kept) {
	const a = k.artifact;
	try {
		const m = dine.states.get(k.machine);
		if (!m) throw new Error("Its machine is not online");
		const bytes = await readWhole((req) => dine.request(m.machine, req), a.id);
		if (a.format === "image") return saveFile(imageName(a), new Uint8Array(bytes), a.media ?? "application/octet-stream");
		saveFile(downloadName(a, a.format === "markdown" ? "md" : "html"), new TextDecoder().decode(bytes), a.format === "markdown" ? "text/markdown" : "text/html");
	} catch (e) {
		toast(e instanceof Error ? e.message : String(e), "bad");
	}
}

/** /artifacts: every document the person may see, as a table in days, filtered by kind and sorted. */
export function ArtifactsPage({ dine }: { dine: Dine }) {
	const { data, store } = useArtifacts(dine);
	const [kind, setKind] = useState<ArtifactKind>("all");
	const [sort, setSort] = useState<ArtifactSort>("newest");
	const now = Date.now();
	const counts = kindCounts(data.list);
	const days = artifactDays(data.list, { kind, sort }, now);
	const copyLink = async (k: Kept) => {
		const url = new URL(atBase(formatRoute({ view: { name: "artifact", id: k.artifact.id }, nav: { kind: "all" }, filter: "all" }), BASE), location.href).href;
		const ok = await copyText(url, { clipboard: navigator.clipboard, fallback: domFallback });
		toast(ok ? "Copied the link" : "Could not copy", ok ? "ok" : "bad");
	};
	const remove = (k: Kept) => store.remove(k).then(() => toast(`Deleted ${k.artifact.title}`), (e) => toast(e instanceof Error ? e.message : String(e), "bad"));
	return (
		<main class="content arts-page">
			<div class="arts-head">
				<div>
					<h1>
						Artifacts
						{data.loaded && <span class="arts-count">{counts.all === 1 ? "1 item" : `${counts.all} items`}</span>}
					</h1>
					<p class="sub">Reports and pages your agents publish. They stay here after the sandbox is gone, until you delete them.</p>
				</div>
				<CopyCommand text="dine artifact publish" />
			</div>
			{data.error && <p class="tone-bad">{data.error}</p>}
			{!data.loaded ? (
				<span class="skeleton" style="height: 240px" />
			) : !data.list.length ? (
				<p class="hint">No documents yet. Ask an agent for a report or a page and it publishes one here.</p>
			) : (
				<>
					<div class="arts-tools">
						<Segmented<ArtifactKind>
							label="Kind"
							value={kind}
							onChange={setKind}
							options={KINDS.filter((o) => o.value === "all" || counts[o.value] > 0).map((o) => ({
								value: o.value,
								label: (
									<>
										{o.label}
										<span class="arts-n">{counts[o.value]}</span>
									</>
								),
							}))}
						/>
						<FilterChip<ArtifactSort> quiet label="Sort" value={sort} onChange={setSort} options={SORTS} />
					</div>
					<div class="arts-table" role="table" aria-label="Artifacts">
						<div class="arts-row arts-th" role="row">
							<span role="columnheader">Name</span>
							<span role="columnheader">Agent</span>
							<span role="columnheader">Published</span>
							<span role="columnheader" class="num">
								Size
							</span>
							<span role="columnheader">
								<span class="visually-hidden">Actions</span>
							</span>
						</div>
						{days.map((day) => (
							<div key={day.label || "all"} role="rowgroup">
								{day.label && <p class="arts-day">{day.label}</p>}
								{day.items.map((k) => {
									const a = k.artifact;
									const agent = agentOf(dine, k);
									return (
										<div key={a.id} class="arts-row" role="row">
											<span role="cell" class="arts-name">
												<span class={`arts-tile is-${a.format}`} aria-hidden="true">
													{TILE[a.format]}
												</span>
												<span class="arts-text">
													<Link to={{ name: "artifact", id: a.id }} class="arts-title" label={a.title}>
														{a.title}
													</Link>
													<small>{kindText(a)}</small>
												</span>
												{a.untrusted && <UntrustedLabel />}
											</span>
											<span role="cell" class="arts-agent">
												<i class={agent ? "live" : ""} aria-hidden="true" />
												{agent ? (
													<Link to={agent} label={`Open the agent ${a.agent_title}`}>
														{a.agent_title}
													</Link>
												) : (
													<span title="Its sandbox is gone">{a.agent_title}</span>
												)}
											</span>
											<span role="cell" class="arts-time" title={new Date(a.created_ms).toLocaleString()}>
												{published(a.created_ms, now)}
											</span>
											<span role="cell" class="arts-size num">
												{sizeText(a.size)}
											</span>
											<span role="cell" class="arts-acts">
												<button type="button" class="icon-btn" aria-label={`Copy a link to ${a.title}`} title="Copy link" onClick={() => void copyLink(k)}>
													<Icon.link size={16} />
												</button>
												<button type="button" class="icon-btn" aria-label={`Download ${a.title}`} title="Download" onClick={() => void saveOriginal(dine, k)}>
													<Icon.download size={16} />
												</button>
												<RowMenu title={a.title} onOpen={() => goTo({ name: "artifact", id: a.id })} onDelete={() => void remove(k)} />
											</span>
										</div>
									);
								})}
							</div>
						))}
					</div>
				</>
			)}
		</main>
	);
}

/** A command in a code chip with a copy button at its end. */
function CopyCommand({ text }: { text: string }) {
	const [done, setDone] = useState(false);
	const copy = async () => {
		const ok = await copyText(text, { clipboard: navigator.clipboard, fallback: domFallback });
		if (!ok) return toast("Could not copy", "bad");
		setDone(true);
		setTimeout(() => setDone(false), 1500);
	};
	return (
		<div class="arts-cmd">
			<code>
				<span aria-hidden="true">$ </span>
				{text}
			</code>
			<button type="button" class="icon-btn" aria-label={done ? "Copied" : `Copy ${text}`} title="Copy" onClick={() => void copy()}>
				{done ? <Icon.check size={15} /> : <Icon.copy size={15} />}
			</button>
		</div>
	);
}

/** The row's "more" menu: open it, or delete it after a second press. */
function RowMenu({ title, onOpen, onDelete }: { title: string; onOpen: () => void; onDelete: () => void }) {
	const [open, setOpen] = useState(false);
	const [sure, setSure] = useState(false);
	const wrap = useRef<HTMLDivElement>(null);
	useEffect(() => {
		if (!open) return setSure(false);
		const away = (e: PointerEvent) => !wrap.current?.contains(e.target as Node) && setOpen(false);
		const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
		addEventListener("pointerdown", away);
		addEventListener("keydown", esc);
		wrap.current?.querySelector<HTMLButtonElement>("[role=menuitem]")?.focus();
		return () => {
			removeEventListener("pointerdown", away);
			removeEventListener("keydown", esc);
		};
	}, [open]);
	return (
		<div class="pop" ref={wrap}>
			<button type="button" class="icon-btn" aria-label={`More for ${title}`} title="More" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>
				<Icon.more size={16} />
			</button>
			{open && (
				<div class="pop-menu arts-menu" role="menu" aria-label={title}>
					<button type="button" role="menuitem" class="pop-item" onClick={onOpen}>
						<Icon.open size={15} />
						Open
					</button>
					<button type="button" role="menuitem" class="pop-item tone-bad" onClick={() => (sure ? (setOpen(false), onDelete()) : setSure(true))}>
						<Icon.trash size={15} />
						{sure ? "Press again to delete" : "Delete"}
					</button>
				</div>
			)}
		</div>
	);
}

/** A panel of documents on a workflow's or run's page; nothing when there are none. */
export function ArtifactsPanel({ list }: { list: Kept[] }) {
	if (!list.length) return null;
	return (
		<section class="panel" aria-labelledby="artifacts-h">
			<h2 class="panel-title" id="artifacts-h">
				<Icon.file size={16} />
				Artifacts
			</h2>
			<ArtifactList list={list} empty="" />
		</section>
	);
}

const ON_AGENT = 3;

/** An agent's documents, as links under its header: the newest few, then how many more. */
export function AgentArtifacts({ dine, machine, workspace }: { dine: Dine; machine: string; workspace: string }) {
	const { data } = useArtifacts(dine);
	const mine = ofSandbox(data.list, machine, workspace);
	if (!mine.length) return null;
	return (
		<span class="agent-artifacts" aria-label="Artifacts this agent published">
			{mine.slice(0, ON_AGENT).map(({ artifact: a }) => (
				<Link key={a.id} to={{ name: "artifact", id: a.id }} class="agent-artifact" label={`Artifact: ${a.title}`}>
					<Icon.file size={13} />
					<span>{a.title}</span>
				</Link>
			))}
			{mine.length > ON_AGENT && (
				<Link to={{ name: "artifacts" }} class="agent-artifact">
					{mine.length - ON_AGENT} more
				</Link>
			)}
		</span>
	);
}

/** The file an image document is saved as, with its own extension. */
function imageName(a: Kept["artifact"]): string {
	const ext = { "image/svg+xml": "svg", "image/png": "png", "image/jpeg": "jpg", "image/gif": "gif", "image/webp": "webp" }[a.media ?? ""] ?? "img";
	return downloadName(a, "html").replace(/\.html$/, `.${ext}`);
}
