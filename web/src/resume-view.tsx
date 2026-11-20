// Resume on my computer: one project's work and Claude Code session as a
// script, and the commands that put it in place. Reached through its website,
// one line fetches and applies it; over iroh, the script is downloaded first.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { Row } from "./model";
import { readArchive } from "./recovery";
import { curlLine, packFileUrl, resumeMachine, resumePlan, secondsLeft } from "./resume";
import { askGateway } from "./gateway";
import type { Request } from "./types";
import { Segmented } from "./segmented";
import { Button, Command, Icon, useEscape } from "./ui";

/** How long a link lasts, in words: "5 minutes", "1 minute", "5 seconds". */
const within = (secs: number) => (secs >= 60 ? `${Math.round(secs / 60)} minute${Math.round(secs / 60) === 1 ? "" : "s"}` : `${secs} second${secs === 1 ? "" : "s"}`);

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** It can be resumed elsewhere: the sandbox runs and holds a project. */
export const canResume = (row: Row) => row.workspace.state === "running" && row.workspace.projects.length > 0;

/** The project choice, the download and the two ways to run it. */
export function ResumePanel({ dine, row }: { dine: Dine; row: Row }) {
	const projects = row.workspace.projects;
	const [project, setProject] = useState(projects[0] ?? "");
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const plan = resumePlan(row.workspace, project, resumeMachine(dine.states.size, row.machine.name));
	// Reached through its website, a one-time link carries the pack: nothing to download first.
	const web = !!dine.gateway;
	const download = async () => {
		setBusy(true);
		setError(null);
		try {
			if (web) {
				// A fresh link of its own, since each is good once; the browser writes the file straight to disk.
				const { url } = await askGateway(dine, plan.link(row.machine.id), "pack_link");
				const a = document.createElement("a");
				a.href = packFileUrl(url);
				a.download = plan.file;
				a.click();
				return;
			}
			const bytes = await readArchive((offset) => dine.request(row.machine, plan.request(offset)));
			const a = document.createElement("a");
			a.href = URL.createObjectURL(new Blob([bytes], { type: "text/x-shellscript" }));
			a.download = plan.file;
			a.click();
			setTimeout(() => URL.revokeObjectURL(a.href), 0);
		} catch (e) {
			setError(message(e));
		} finally {
			setBusy(false);
		}
	};
	const downloadButton = (
		<Button class={web ? "" : "btn-primary"} busy={busy} disabled={busy} icon={Icon.download} onClick={() => void download()}>
			{web ? "Download the pack" : `Download ${plan.file}`}
		</Button>
	);
	return (
		<div class="resume">
			<p class="hint">Carries this sandbox's code (branches, uncommitted and untracked files) and its Claude Code session to your computer, its secrets masked.</p>
			{projects.length > 1 && (
				<Segmented
					label="Project"
					value={project}
					options={projects.map((p) => ({ value: p, label: p }))}
					onChange={(p) => {
						setProject(p);
						setError(null);
					}}
				/>
			)}
			{web ? (
				<>
					<PackLine key={project} dine={dine} request={plan.link(row.machine.id)} project={project} />
					<div class="resume-step">
						<p class="hint">Or keep the pack as a file and run it with sh in your clone:</p>
						{downloadButton}
					</div>
				</>
			) : (
				downloadButton
			)}
			{error !== null && (
				<p class="error-text" role="alert">
					Could not pack the work: {error}
				</p>
			)}
			{!web && (
				<div class="resume-step">
					<p class="hint">
						Then run it in your clone of <strong>{project}</strong>. It stops and changes nothing if you have uncommitted changes; add <code>--stash</code> to set them aside.
					</p>
					<Command text={plan.script} />
				</div>
			)}
			<div class="resume-step">
				<p class="hint">Or, with the dine CLI, in your clone:</p>
				<Command text={plan.cli} />
			</div>
			<p class="hint">Either one prints the claude --resume command that continues the conversation.</p>
			<p class="hint">
				What comes from a sandbox is as trustworthy as a stranger's pull request: read the changes before you build or run them, and resume the conversation with Claude Code asking before it acts.
			</p>
		</div>
	);
}

/** The one line that fetches and applies the pack, from a link made as it shows; a new one once it is used or expired. */
function PackLine({ dine, request, project }: { dine: Dine; request: Request; project: string }) {
	const [link, setLink] = useState<{ url: string; expires: number; made: number } | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [round, setRound] = useState(0);
	const [, redraw] = useState(0);
	useEffect(() => {
		let live = true;
		setLink(null);
		setError(null);
		askGateway(dine, request, "pack_link").then(
			(r) => live && setLink({ url: r.url, expires: r.expires_secs, made: Date.now() }),
			(e) => live && setError(message(e)),
		);
		return () => void (live = false);
		// One project's request never changes (the panel keys this by project); `round` asks again.
	}, [round]);
	// Redraws once the link expires.
	useEffect(() => {
		if (!link) return;
		const t = setTimeout(() => redraw((n) => n + 1), secondsLeft(link.made, link.expires, Date.now()) * 1000 + 50);
		return () => clearTimeout(t);
	}, [link]);
	const expired = link !== null && secondsLeft(link.made, link.expires, Date.now()) === 0;
	return (
		<div class="resume-step">
			<p class="hint">
				Run this in your clone of <strong>{project}</strong>. It works once, within {within(link?.expires ?? 300)}.
			</p>
			{error !== null ? (
				<p class="error-text" role="alert">
					Could not make the line: {error}
				</p>
			) : !link ? (
				<span class="skeleton resume-line-wait" />
			) : expired ? (
				<p class="resume-expired">This line expired. Make a new one.</p>
			) : (
				<Command text={curlLine(link.url)} />
			)}
			<p class="hint">
				It stops and changes nothing if you have uncommitted changes; end it with <code>sh -s -- --stash</code> instead of <code>sh</code> to set them aside.
			</p>
			<Button class="btn-quiet resume-again" icon={Icon.refresh} disabled={!link && error === null} onClick={() => setRound((n) => n + 1)}>
				New line
			</Button>
		</div>
	);
}

/** The panel as a dialog over the agent screen, like Resize. */
export function ResumeSheet({ dine, row, onClose, closing }: { dine: Dine; row: Row; onClose: () => void; closing: boolean }) {
	useEscape(onClose);
	const sheet = useRef<HTMLElement>(null);
	// Focus moves into the sheet when it opens and back to what opened it when it closes.
	useEffect(() => {
		const opener = document.activeElement as HTMLElement | null;
		sheet.current?.focus();
		return () => opener?.focus?.();
	}, []);
	return (
		<div class={`menu-wrap${closing ? " closing" : ""}`}>
			<div class="menu-scrim" onClick={onClose} />
			<section ref={sheet} tabIndex={-1} class="resize-sheet" role="dialog" aria-modal="true" aria-labelledby="resume-title">
				<span class="sheet-grab" aria-hidden="true" />
				<header class="resize-sheet-head">
					<span>
						<strong id="resume-title">Resume on my computer</strong>
						<small>
							{row.workspace.projects.join(", ")} · {row.machine.name}
						</small>
					</span>
					<button class="icon-btn" aria-label="Close" onClick={onClose}>
						<Icon.close size={18} />
					</button>
				</header>
				<ResumePanel dine={dine} row={row} />
			</section>
		</div>
	);
}
