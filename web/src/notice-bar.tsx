// One slim bar above the agent's terminal, never over it: dine's warnings
// about the agent, newest first, each in full however many lines it takes. Collapsed it shows the
// newest with a count of the rest; each can be dismissed until its
// finding changes, and each offers its one action.

import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { Row } from "./model";
import { agentNotices, askedLine, loadDismissed, saveDismissed, shown, summaryLine, type Notice } from "./notices";
import type { AgentMessage } from "./types";
import { Button, Icon, toast } from "./ui";

const ASK =
	"Integrate and push your finished work now: merge or rebase each finished branch (worktrees included) into the branch you ship, commit what is uncommitted, run the tests, push, and remove worktrees you no longer need. Then stop.";

/** A request sent from this bar, and what became of it. */
interface Asked {
	key: string;
	sending: boolean;
	id: number | null;
	message: AgentMessage | null;
}

/** `compact` (a phone): one chip with the newest warning's title, opening the full list over the terminal, so the
 * terminal never gives a row to more than the chip. */
export function NoticeBar({ dine, row, onMoreMemory, compact, expanded }: { dine: Dine; row: Row; onMoreMemory: () => void; compact?: boolean; expanded?: boolean }) {
	const agentId = row.agent.id;
	const all = agentNotices(row.agent, row.workspace, Date.now());
	const [dismissed, setDismissed] = useState(() => loadDismissed(agentId));
	const [open, setOpen] = useState(!!expanded);
	const [asked, setAsked] = useState<Asked | null>(null);
	const [interrupting, setInterrupting] = useState<string | null>(null);
	useEffect(() => setDismissed(loadDismissed(agentId)), [agentId]);
	useEffect(() => {
		if (!compact || !open) return;
		const esc = (e: KeyboardEvent) => {
			if (e.key !== "Escape") return;
			e.preventDefault();
			setOpen(false);
		};
		window.addEventListener("keydown", esc);
		return () => window.removeEventListener("keydown", esc);
	}, [compact, open]);

	// Follows a sent request until the agent has taken it.
	useEffect(() => {
		if (asked?.id == null || asked.message?.read_ms) return;
		const t = setInterval(async () => {
			const r = await dine.request(row.machine, { op: "messages", agent: agentId }).catch(() => null);
			if (r?.result !== "messages") return;
			const m = r.messages.find((x) => x.id === asked.id) ?? null;
			setAsked((a) => (a && a.id === asked.id ? { ...a, message: m } : a));
		}, 3000);
		return () => clearInterval(t);
	}, [asked?.id, asked?.message?.read_ms, agentId]);

	const list = shown(all, dismissed);
	if (list.length === 0) return null;

	const dismiss = (n: Notice) => {
		const next = new Set(dismissed).add(n.key);
		setDismissed(next);
		saveDismissed(agentId, next, all);
	};
	// The only way dine's words reach the agent: its owner clicks.
	const ask = async (n: Notice, text: string) => {
		setAsked({ key: n.key, sending: true, id: null, message: null });
		const r = await dine.request(row.machine, { op: "send_message", agent: agentId, text }).catch(() => null);
		const queued = r?.result === "message_queued" ? r.id : null;
		setAsked({ key: n.key, sending: false, id: queued, message: queued === null ? null : { id: queued, text, from: "", queued_ms: Date.now() } });
	};
	// Esc into its terminal: what its owner would press. No prompt is typed.
	const interrupt = async (n: Notice) => {
		setInterrupting(n.key);
		const r = await dine.request(row.machine, { op: "interrupt", agent: agentId }).catch(() => null);
		setInterrupting(null);
		toast(r?.result === "ok" ? "Sent Esc to its terminal." : `Could not interrupt it${r?.result === "error" ? `: ${r.message}` : ""}.`, r?.result === "ok" ? "ok" : "bad");
	};
	const lines = open ? list : list.slice(0, 1);
	const more = compact ? null : summaryLine(list);
	const newest = list[0];
	const icon = (n: Notice) => (n.kind === "unpushed" ? <Icon.branch size={16} /> : n.kind === "oom" ? <Icon.memory size={16} /> : <Icon.alert size={16} />);

	const bar = (
		<div class={`notice-bar${open ? " open" : ""}${compact ? " notice-pop" : ""}`} role="status" aria-label="Warnings about this agent">
			{lines.map((n) => {
				const sent = asked?.key === n.key ? asked : null;
				return (
					<div class={`notice-line notice-${n.kind}`} key={n.key}>
						<span class="notice-icon">{icon(n)}</span>
						<span class="notice-text">
							<strong>{n.title}</strong> {sent && !sent.sending ? askedLine(sent.message) : n.text}
						</span>
						{n.action === "more_memory" && (
							<Button class="btn-quiet notice-act" onClick={onMoreMemory}>
								More memory
							</Button>
						)}
						{n.action === "ask_push" && sent?.id == null && (
							<Button class="btn-quiet notice-act" busy={!!sent?.sending} disabled={!!sent?.sending} onClick={() => void ask(n, ASK)}>
								Ask it to push
							</Button>
						)}
						{n.action === "interrupt" && (
							<Button class="btn-quiet notice-act" busy={interrupting === n.key} disabled={interrupting === n.key} onClick={() => void interrupt(n)}>
								Interrupt
							</Button>
						)}
						{n.action === "ask_continue" && n.prompt && sent?.id == null && (
							<Button class="btn-quiet notice-act" busy={!!sent?.sending} disabled={!!sent?.sending} onClick={() => void ask(n, n.prompt!)}>
								Ask it to continue
							</Button>
						)}
						<button type="button" class="icon-btn notice-x" aria-label={`Dismiss: ${n.title}`} title="Dismiss" onClick={() => dismiss(n)}>
							<Icon.close size={16} />
						</button>
					</div>
				);
			})}
			{more && (
				<button type="button" class="notice-more" aria-expanded={open} onClick={() => setOpen(!open)}>
					{open ? "Show fewer" : more}
				</button>
			)}
		</div>
	);
	if (!compact) return bar;
	return (
		<div class="notice-wrap">
			<button type="button" class={`notice-chip notice-${newest.kind}`} aria-expanded={open} aria-label={`${list.length === 1 ? "Warning" : `${list.length} warnings`}: ${newest.title}. Show`} onClick={() => setOpen(!open)}>
				<span class="notice-icon">{icon(newest)}</span>
				<span class="notice-chip-text">{newest.title}</span>
				{list.length > 1 && <span class="notice-chip-more">+{list.length - 1}</span>}
			</button>
			{open && (
				<>
					<div class="notice-scrim" onClick={() => setOpen(false)} />
					{bar}
				</>
			)}
		</div>
	);
}
