// The right panel's Changes tab: how many uncommitted changes the sandbox
// holds, each changed file with its lines, and a file's diff with line
// numbers. It reads the same `changes` and `diff` requests as the full screen.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { digits, Line } from "./changes";
import { parseDiff, plural, sentence, splitPath } from "./changes-view";
import { changesTitle, sharedBranch, type Row } from "./model";
import type { ProjectChanges } from "./types";
import { Icon } from "./ui";

const SHOWN = 400;

export function ChangesPane({ dine, row }: { dine: Dine; row: Row }) {
	const [projects, setProjects] = useState<ProjectChanges[] | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [open, setOpen] = useState<{ project: string; path: string } | null>(null);
	const ws = row.workspace.id;
	useEffect(() => {
		let live = true;
		const load = () =>
			dine
				.request(row.machine, { op: "changes", workspace: ws })
				.then((r) => {
					if (r.result !== "changes") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
					if (live) (setProjects(r.projects), setError(null));
				})
				.catch((e) => live && setError(e instanceof Error ? e.message : String(e)));
		void load();
		const t = setInterval(() => document.visibilityState === "visible" && void load(), 5000);
		return () => {
			live = false;
			clearInterval(t);
		};
	}, [ws, row.machine.id]);
	useEffect(() => setOpen(null), [ws]);

	if (open) return <Diff dine={dine} row={row} project={open.project} path={open.path} onBack={() => setOpen(null)} />;
	if (error && !projects) return <p class="pane-note error-text" role="alert">{sentence(error)}</p>;
	if (!projects) return <p class="pane-note">Reading the changes…</p>;
	const files = projects.flatMap((p) => p.files);
	const added = files.reduce((n, f) => n + (f.added ?? 0), 0);
	const removed = files.reduce((n, f) => n + (f.removed ?? 0), 0);
	return (
		<div class="changes-pane">
			<p class="pane-sum">
				<strong>{changesTitle(files.length, sharedBranch(row.workspace) ?? (projects.length === 1 ? projects[0].branch : null))}</strong>
				{files.length > 0 && (
					<span class="ch-stat">
						<span class="plus">+{added}</span>
						<span class="minus">-{removed}</span>
					</span>
				)}
			</p>
			{error && <p class="pane-note">Could not refresh. {sentence(error)}</p>}
			{projects.map((p) => (
				<section key={p.name} class="pane-project">
					{projects.length > 1 && (
						<h3>
							<Icon.folder size={14} />
							{p.name}
						</h3>
					)}
					<ul class="pane-files">
						{p.files.map((f) => {
							const [dir, base] = splitPath(f.path);
							return (
								<li key={f.path}>
									<button class="pane-file" onClick={() => setOpen({ project: p.name, path: f.path })} title={f.path}>
										<span class="pane-name">
											{base}
											{dir && <small>{dir.slice(0, -1)}</small>}
										</span>
										{(f.status === "added" || f.status === "untracked") && <span class="new-badge">New</span>}
										{f.added === null ? (
											<span class="ch-stat bin">binary</span>
										) : (
											<span class="ch-stat">
												{f.added > 0 && <span class="plus">+{f.added}</span>}
												{(f.removed ?? 0) > 0 && <span class="minus">-{f.removed}</span>}
											</span>
										)}
									</button>
								</li>
							);
						})}
					</ul>
					{p.more_files && <p class="pane-note">More files changed than are listed.</p>}
				</section>
			))}
		</div>
	);
}

function Diff({ dine, row, project, path, onBack }: { dine: Dine; row: Row; project: string; path: string; onBack: () => void }) {
	const [text, setText] = useState<string | null>(null);
	const [error, setError] = useState<string | null>(null);
	const top = useRef<HTMLDivElement>(null);
	useEffect(() => {
		let live = true;
		setText(null);
		setError(null);
		dine
			.request(row.machine, { op: "diff", workspace: row.workspace.id, project, path })
			.then((r) => {
				if (r.result !== "diff") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
				if (live) setText(r.text);
			})
			.catch((e) => live && setError(e instanceof Error ? e.message : String(e)));
		return () => {
			live = false;
		};
	}, [row.workspace.id, project, path]);
	const parsed = text === null ? null : parseDiff(text);
	return (
		<div class="changes-pane" ref={top}>
			<button class="pane-back" onClick={onBack}>
				<Icon.back size={16} />
				<span class="mono">{path}</span>
			</button>
			{error && <p class="pane-note error-text" role="alert">{sentence(error)}</p>}
			{!error && !parsed && <p class="pane-note">Reading the diff…</p>}
			{parsed && parsed.rows.length === 0 && <p class="pane-note">No lines to show.</p>}
			{parsed && parsed.rows.length > 0 && (
				<div class="ch-code scroll pane-code" style={`--d: ${digits(parsed)}`} role="region" aria-label={`Diff of ${path}`}>
					{parsed.rows.slice(0, SHOWN).map((r, i) => (
						<Line key={i} r={r} />
					))}
					{parsed.rows.length > SHOWN && <p class="pane-note">{plural(parsed.rows.length - SHOWN, "more line", "more lines")} not shown.</p>}
				</div>
			)}
		</div>
	);
}
