// Recover, Restore checkpoint and Download files: the ways back from a
// crash that dine could not get past by itself.

import { useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { Row } from "./model";
import { archiveName, checkpointRows, failureLogName, readArchive, type CheckpointRow } from "./recovery";
import { Button, Icon, toast } from "./ui";

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Starts the sandbox, or its crashed agents, again with their files and conversations. */
export function RecoverButton({ dine, row, primary, label = "Recover" }: { dine: Dine; row: Row; primary?: boolean; label?: string }) {
	const [busy, setBusy] = useState(false);
	const recover = async () => {
		setBusy(true);
		try {
			const r = await dine.request(row.machine, { op: "recover", workspace: row.workspace.id });
			if (r.result === "error") throw new Error(r.message);
			toast("Recovering: its files and conversation come back with it");
		} catch (e) {
			toast(`Could not recover: ${message(e)}`, "bad");
		} finally {
			setBusy(false);
		}
	};
	return (
		<Button class={primary ? "btn-primary" : undefined} busy={busy} disabled={busy} icon={Icon.refresh} onClick={() => void recover()}>
			{label}
		</Button>
	);
}

/** Every project's files as of its last checkpoint, also while the sandbox is down. */
export function DownloadFilesButton({ dine, row }: { dine: Dine; row: Row }) {
	const [busy, setBusy] = useState(false);
	const download = async () => {
		setBusy(true);
		try {
			const bytes = await readArchive((offset) => dine.request(row.machine, { op: "files_archive", workspace: row.workspace.id, offset }));
			const a = document.createElement("a");
			a.href = URL.createObjectURL(new Blob([bytes], { type: "application/gzip" }));
			a.download = archiveName(row.workspace.name);
			a.click();
			setTimeout(() => URL.revokeObjectURL(a.href), 0);
		} catch (e) {
			toast(`Could not download the files: ${message(e)}`, "bad");
		} finally {
			setBusy(false);
		}
	};
	return (
		<Button busy={busy} disabled={busy} icon={Icon.download} onClick={() => void download()}>
			Download files
		</Button>
	);
}

/** Opens the full log of the sandbox's last failure (the command dine ran, how it ended, all it printed, its unit's journal and the sandbox's own logs), to read or download. */
export function FailureLogButton({ dine, row }: { dine: Dine; row: Row }) {
	const [log, setLog] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	const open = async () => {
		if (log !== null) return setLog(null);
		setBusy(true);
		try {
			const r = await dine.request(row.machine, { op: "failure_log", workspace: row.workspace.id });
			if (r.result !== "failure_log") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
			setLog(r.log ?? "");
		} catch (e) {
			toast(`Could not read the log: ${message(e)}`, "bad");
		} finally {
			setBusy(false);
		}
	};
	const download = () => {
		const a = document.createElement("a");
		a.href = URL.createObjectURL(new Blob([log ?? ""], { type: "text/plain" }));
		a.download = failureLogName(row.workspace.name);
		a.click();
		setTimeout(() => URL.revokeObjectURL(a.href), 0);
	};
	return (
		<>
			<Button busy={busy} disabled={busy} icon={Icon.file} aria-expanded={log !== null} onClick={() => void open()}>
				{log === null ? "Show full log" : "Hide full log"}
			</Button>
			{log !== null && (
				<div class="failure-log panel">
					{log === "" ? (
						<p class="hint">This machine kept no log of this failure. Machines keep one for every failure from this version on.</p>
					) : (
						<>
							<pre tabIndex={0} aria-label="Full log of the failure">{log}</pre>
							<Button class="btn-quiet" icon={Icon.download} onClick={download}>
								Download log
							</Button>
						</>
					)}
				</div>
			)}
		</>
	);
}

/** Opens the list of checkpoints; each can be restored while the sandbox runs. */
export function CheckpointsButton({ dine, row }: { dine: Dine; row: Row }) {
	const [list, setList] = useState<CheckpointRow[] | null>(null);
	const [busy, setBusy] = useState<string | null>(null);
	const running = row.workspace.state === "running";
	const open = async () => {
		if (list) return setList(null);
		setBusy("list");
		try {
			const r = await dine.request(row.machine, { op: "checkpoints", workspace: row.workspace.id });
			if (r.result !== "checkpoints") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
			setList(checkpointRows(r.checkpoints));
		} catch (e) {
			toast(`Could not list the checkpoints: ${message(e)}`, "bad");
		} finally {
			setBusy(null);
		}
	};
	const restore = async (c: CheckpointRow) => {
		setBusy(c.key);
		try {
			const r = await dine.request(row.machine, { op: "restore_checkpoint", workspace: row.workspace.id, project: c.project, checkpoint: c.id });
			if (r.result === "error") throw new Error(r.message);
			toast(`${c.project} is back as it was (${c.label}); how it was a moment ago is a checkpoint too`);
			setList(null);
		} catch (e) {
			toast(`Could not restore: ${message(e)}`, "bad");
		} finally {
			setBusy(null);
		}
	};
	return (
		<>
			<Button busy={busy === "list"} disabled={busy !== null} icon={Icon.clock} aria-expanded={list !== null} onClick={() => void open()}>
				Restore checkpoint
			</Button>
			{list && (
				<div class="checkpoints panel">
					{list.length === 0 ? (
						<p class="hint">No checkpoints yet. dine saves one at the end of every turn and every five minutes.</p>
					) : (
						<>
							{!running && <p class="hint">Start the sandbox to restore one. Download files works now.</p>}
							<ul>
								{list.map((c) => (
									<li key={c.key}>
										<span>
											<strong>{c.project}</strong> {c.label}
										</span>
										<Button class="btn-quiet" busy={busy === c.key} disabled={!running || busy !== null} icon={Icon.refresh} onClick={() => void restore(c)}>
											Restore
										</Button>
									</li>
								))}
							</ul>
						</>
					)}
				</div>
			)}
		</>
	);
}
