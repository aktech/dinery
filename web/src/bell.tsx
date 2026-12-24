// The bell: the signed-in person's notices from every machine. Messages
// agents sent are a line each; what dine noticed by itself folds into one
// line per kind, and the count is of lines, so it stays quiet. Opening a
// notice goes where it points and marks it read on the machine that holds it.

import { createPortal } from "preact/compat";
import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { badge, fresh, headline, merge, rows, type BellEntry, type BellRow } from "./inbox";
import { goToPath } from "./link";
import { elapsed } from "./model";
import { Icon, useEscape, useMedia, usePresence } from "./ui";
import { useChanges } from "./motion";
import { useOnRouteChange } from "./route-change";
import { askPushOnce } from "./push-ask";
import { ios } from "./shell";
import "./notifications.css";
import { Riso } from "./riso";
import { UntrustedLabel } from "./bare-view";

/** The unread count the header's bell last showed, for a page that keeps the bell elsewhere (the agent screen's More on a phone). */
let unread = 0;
const hearers = new Set<(n: number) => void>();
function tellUnread(n: number) {
	if (n === unread) return;
	unread = n;
	hearers.forEach((f) => f(n));
}

/** How many notification lines are unread, kept current while a bell is mounted. */
export function useBellUnread(): number {
	const [n, setN] = useState(unread);
	useEffect(() => {
		hearers.add(setN);
		setN(unread);
		return () => void hearers.delete(setN);
	}, []);
	return n;
}

const OPEN = "dine:bell";

/** Opens the header's bell, wherever its button is hidden. */
export const openBell = () => dispatchEvent(new CustomEvent(OPEN));

/** At most one read of every bell this often, however often the machines change. */
const EVERY_MS = 2000;

/** Every online machine's bell, kept fresh as the machines change. */
function useBell(dine: Dine): [BellEntry[], () => void] {
	const [list, setList] = useState<BellEntry[]>([]);
	const last = useRef(0);
	const timer = useRef<number | null>(null);
	const read = useRef<() => void>(() => {});
	const seen = useRef<BellEntry[] | null>(null);
	read.current = () => {
		last.current = Date.now();
		const online = [...dine.states.values()].filter((s) => s.link === "online");
		void Promise.all(
			online.map((s) =>
				dine.request(s.machine, { op: "inbox" }).then(
					(r) => ({ machine: s.machine.id, items: r.result === "inbox" ? r.items : [] }),
					// An older machine has no bell.
					() => ({ machine: s.machine.id, items: [] }),
				),
			),
		).then((bells) => {
			const next = merge(bells);
			// The desktop app has no Web Push: it pops up new agent messages itself.
			dine.announce(fresh(seen.current, next));
			// The iPhone app asks iOS for notifications once, the first time an agent needs input (push-ask.ts).
			askPushOnce(!!ios, next, dine.notificationsOn, () => dine.enableNotifications());
			seen.current = next;
			setList(next);
		});
	};
	useEffect(() => {
		const soon = () => {
			if (timer.current !== null) return;
			const wait = Math.max(0, last.current + EVERY_MS - Date.now());
			timer.current = window.setTimeout(() => {
				timer.current = null;
				read.current();
			}, wait);
		};
		soon();
		const off = dine.subscribe(soon);
		return () => {
			off();
			if (timer.current !== null) clearTimeout(timer.current);
		};
	}, [dine]);
	return [list, () => read.current()];
}

/** `opener`: this bell is the one openBell opens. */
export function Bell({ dine, class: cls, opener }: { dine: Dine; class?: string; opener?: boolean }) {
	const [list, refresh] = useBell(dine);
	const [open, setOpen] = useState(false);
	const box = useRef<HTMLDivElement>(null);
	const panel = useRef<HTMLDivElement>(null);
	const [at, setAt] = useState<{ top: number; left: number; from: number } | null>(null);
	// The panel grows out of the bell and shrinks back into it (motion.css).
	const shown = usePresence(open, 150);
	// On a desk the bell sits in the sidebar, which scrolls: the panel is placed by the button, over everything.
	const desk = useMedia("(min-width: 761px)");
	const lines = rows(list);
	const n = badge(lines);
	// A count that changes while the bell is on screen pops, so a new notice is seen arriving.
	const bumped = useChanges(n);
	const [unfolded, setUnfolded] = useState<string | null>(null);
	useEffect(() => tellUnread(n), [n]);
	useEffect(() => {
		if (!opener) return;
		const on = () => {
			refresh();
			setAt(null);
			setOpen(true);
		};
		addEventListener(OPEN, on);
		return () => removeEventListener(OPEN, on);
	}, [opener]);
	useEscape(() => setOpen(false));
	useOnRouteChange(() => setOpen(false));
	useEffect(() => {
		if (!open) return;
		const away = (e: PointerEvent) => {
			const t = e.target as Node;
			if (!box.current?.contains(t) && !panel.current?.contains(t)) setOpen(false);
		};
		addEventListener("pointerdown", away);
		return () => removeEventListener("pointerdown", away);
	}, [open]);

	const markRead = async (entries: BellEntry[]) => {
		const by = new Map<string, string[]>();
		for (const e of entries.filter((x) => !x.read)) by.set(e.machine, [...(by.get(e.machine) ?? []), e.notice.id]);
		await Promise.all(
			[...by].map(([id, ids]) => {
				const m = dine.states.get(id)?.machine;
				return m ? dine.request(m, { op: "inbox_read", ids }).catch(() => {}) : null;
			}),
		);
		refresh();
	};

	const now = Date.now();
	const entry = (e: BellEntry, more?: { row: BellRow; open: boolean }) => (
		<button
			class={`bell-item${e.read ? "" : " unread"}`}
			aria-expanded={more ? more.open : undefined}
			onClick={() => {
				if (more) return setUnfolded(more.open ? null : more.row.key);
				setOpen(false);
				goToPath(e.notice.link);
				void markRead([e]);
			}}
		>
			<span class="bell-dot" aria-hidden="true" />
			<span class="bell-main">
				<span class="bell-title">{headline(e.notice.kind, e.notice.title)}</span>
				{e.notice.text && <span class="bell-text">{e.notice.text.split("\n")[0]}</span>}
				{e.notice.untrusted && <UntrustedLabel />}
				<span class="bell-meta">
					{more ? `and ${more.row.entries.length - 1} more, ` : ""}
					{e.notice.machine}, {elapsed(e.notice.at_ms, now)} ago
				</span>
			</span>
		</button>
	);
	return (
		<div class={`bell${cls ? ` ${cls}` : ""}`} ref={box}>
			<button
				class="icon-btn bell-btn"
				aria-label={n ? `Notifications, ${n} unread` : "Notifications"}
				aria-expanded={open}
				aria-haspopup="dialog"
				onClick={(e) => {
					if (!open) {
						refresh();
						const r = e.currentTarget.getBoundingClientRect();
						const left = Math.max(8, Math.min(r.left, innerWidth - 368));
						setAt({ top: r.bottom + 6, left, from: r.left + r.width / 2 - left });
					}
					setOpen(!open);
				}}
			>
				<Riso.bell size={22} />
				{n > 0 && (
					<span key={bumped} class={`bell-count${bumped ? " bumped" : ""}`} aria-hidden="true">
						{n > 99 ? "99+" : n}
					</span>
				)}
			</button>
			{shown.mounted &&
				createPortal(
					<div ref={panel} class={`bell-panel${shown.closing ? " closing" : ""}`} role="dialog" aria-label="Notifications" style={desk && at ? { position: "fixed", top: at.top, left: at.left, transformOrigin: `${at.from}px 0` } : undefined}>
						<div class="bell-head">
							<strong>Notifications</strong>
							<button class="quiet-link" disabled={n === 0} onClick={() => void markRead(list)}>
								Mark all read
							</button>
						</div>
						{list.length === 0 ? (
							<p class="hint bell-empty">
								<Icon.bell size={16} />
								Nothing yet. Messages your agents send you, and what happened to your agents and machines, show here.
							</p>
						) : (
							<ul class="bell-list">
								{lines.map((row) => {
									const [first] = row.entries;
									if (row.entries.length === 1) return <li key={row.key}>{entry(first)}</li>;
									const open = unfolded === row.key;
									return (
										<li key={row.key}>
											{entry({ ...first, read: row.entries.every((e) => e.read) }, { row, open })}
											{open && (
												<ul class="bell-list bell-group">
													{row.entries.map((e) => (
														<li key={`${e.machine}:${e.notice.id}`}>{entry(e)}</li>
													))}
												</ul>
											)}
										</li>
									);
								})}
							</ul>
						)}
						<button
							class="quiet-link bell-settings"
							onClick={() => {
								setOpen(false);
								goToPath("/settings/notifications");
							}}
						>
							<Icon.sliders size={14} />
							Notification settings
						</button>
					</div>,
					document.body,
				)}
		</div>
	);
}
