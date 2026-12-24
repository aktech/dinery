// /network: every machine's network audit at once. Calls counted per
// machine, sandbox and host over the last hour or day, or only the refusals,
// newest first; a machine that did not answer is named under the table.

import { useEffect, useState } from "preact/hooks";
import { ago } from "./changes-view";
import type { Dine, MachineState } from "./dine";
import { rows as allRows, subtitle, title, type Row } from "./model";
import { filterFleet, fleetBlocked, fleetCsv, fleetNotes, fleetRows, fleetTotals, groupFleet, matchHost, rowCalls, sortFleet, type FleetGroup, type FleetKey, type FleetRow } from "./net-view";
import { sizeText } from "./artifacts-view";
import { saveFile } from "./save-file";
import { FiltersButton } from "./filter-chip";
import { Segmented, ToggleGroup } from "./segmented";
import type { NetPart, NetQuery } from "./types";
import { Button, Icon } from "./ui";
import "./net-page.css";

type Span = "hour" | "day";
const SPAN: Record<Span, { ms: number; words: string }> = {
	hour: { ms: 3_600_000, words: "in the last hour" },
	day: { ms: 86_400_000, words: "in the last 24 hours" },
};
const POLL_MS = 10_000;
const WAIT_MS = 15_000;
const LIMIT = 500;

const failed = (machine: string, error: string): NetPart => ({ machine, records: [], more: false, rows: [], lost: 0, error });
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** One machine's answer, or a part that says why there is none. */
function ask(dine: Dine, m: MachineState, query: NetQuery, summary: boolean): Promise<NetPart[]> {
	if (m.link !== "online") return Promise.resolve([failed(m.machine.name, "it is offline")]);
	const late = new Promise<never>((_, no) => setTimeout(() => no(new Error(`no answer in ${WAIT_MS / 1000} s`)), WAIT_MS));
	return Promise.race([dine.request(m.machine, { op: "net_audit", query, summary, fleet: false }), late]).then(
		(r) => (r.result === "net_audit" ? r.parts : [failed(m.machine.name, r.result === "error" ? r.message : `unexpected reply ${r.result}`)]),
		(e) => [failed(m.machine.name, message(e))],
	);
}

export function NetworkPage({ dine }: { dine: Dine }) {
	const [span, setSpan] = useState<Span>("hour");
	const [blocked, setBlocked] = useState(false);
	const [q, setQ] = useState("");
	const [view, setView] = useState<View>({ machines: [], creds: "any", group: "pair", sort: { key: "requests", dir: "desc" } });
	/** The last log read, with the choices it answers: a new choice keeps it on screen until its own answer comes, instead of blanking the page. */
	const [shown, setShown] = useState<{ parts: NetPart[]; span: Span; blocked: boolean } | null>(null);
	/** The table row whose calls the details panel shows. */
	const [open, setOpen] = useState<FleetGroup | null>(null);
	const machines = [...dine.states.values()];
	const key = machines.map((m) => `${m.machine.id}:${m.link}`).join(",");
	useEffect(() => {
		let live = true;
		const load = () => {
			const query: NetQuery = { since_ms: Date.now() - SPAN[span].ms, ...(blocked ? { blocked_only: true, limit: LIMIT } : {}) };
			void Promise.all(machines.map((m) => ask(dine, m, query, !blocked))).then((all) => live && setShown({ parts: all.flat(), span, blocked }));
		};
		load();
		const t = setInterval(() => document.visibilityState === "visible" && load(), POLL_MS);
		const shown = () => document.visibilityState === "visible" && load();
		document.addEventListener("visibilitychange", shown);
		return () => {
			live = false;
			clearInterval(t);
			document.removeEventListener("visibilitychange", shown);
		};
	}, [key, span, blocked]);

	const sandboxes = allRows(dine);
	const sandboxOf = (machine: string, ws: string) => sandboxes.find((r) => r.machine.name === machine && r.workspace.id === ws);
	const parts = shown?.parts ?? null;
	const words = shown ? SPAN[shown.span].words : SPAN[span].words;
	const stale = !!shown && (shown.span !== span || shown.blocked !== blocked);
	const counts = shown && !shown.blocked ? fleetRows(shown.parts) : null;
	const set = (v: Partial<View>) => setView({ ...view, ...v });
	const machinesSeen = [...new Set([...machines.map((m) => m.machine.name), ...(counts ?? []).map((r) => r.machine)])].sort();
	const csv = () => {
		if (!counts) return;
		const name = (r: FleetRow) => {
			const s = sandboxOf(r.machine, r.sandbox);
			return s ? title(s) : r.sandbox;
		};
		saveFile("dine-network.csv", fleetCsv(sortFleet(keptRows(counts, q, view, sandboxOf), view.sort.key, view.sort.dir), name), "text/csv");
	};
	return (
		<main class="content net-page" aria-busy={stale}>
			<div class="page-head">
				<h1 class="head-with-icon">
					<Icon.network size={24} />
					Network
				</h1>
				<p class="sub">Every outbound call your sandboxes made, and what was blocked. Only the destination is logged, never the content.</p>
			</div>
			<div class="net-tools" role="search" aria-label="Filter the network log">
				<label class="net-find">
					<Icon.search size={15} />
					<input type="search" aria-label="Search the network log" placeholder={blocked ? "Search hosts" : "Search sandboxes or hosts"} value={q} onInput={(e) => setQ(e.currentTarget.value)} autoCapitalize="off" autoCorrect="off" spellcheck={false} />
				</label>
				<div class="net-opts">
				{!blocked && (
					<FiltersButton
						active={(view.machines.length ? 1 : 0) + (view.creds !== "any" ? 1 : 0) + (view.group !== "pair" ? 1 : 0)}
						sections={[
							{ label: "Machine", multi: true, options: machinesSeen.map((m) => ({ value: m, label: m })), picked: view.machines, onPick: (m) => setView((v) => ({ ...v, machines: v.machines.includes(m) ? v.machines.filter((x) => x !== m) : [...v.machines, m] })) },
							{ label: "Credential", multi: false, options: [{ value: "any", label: "Any" }, { value: "with", label: "With a credential" }, { value: "without", label: "Without one" }], picked: [view.creds], onPick: (c) => setView((v) => ({ ...v, creds: c as View["creds"] })) },
							{ label: "Group by", multi: false, options: [{ value: "pair", label: "Sandbox and host" }, { value: "host", label: "Host" }, { value: "sandbox", label: "Sandbox" }], picked: [view.group], onPick: (g) => setView((v) => ({ ...v, group: g as Group })) },
						]}
					/>
				)}
				<Segmented<Span>
					label="Time"
					value={span}
					onChange={setSpan}
					options={[
						{ value: "hour", label: "1h", title: "The last hour" },
						{ value: "day", label: "24h", title: "The last 24 hours" },
					]}
				/>
				<button type="button" class={`net-blocked-btn${blocked ? " on" : ""}`} aria-pressed={blocked} onClick={() => setBlocked(!blocked)}>
					<i aria-hidden="true" />
					Blocked only
				</button>
				{!blocked && <button type="button" class="icon-btn net-csv" aria-label="Download as CSV" title="Download as CSV" disabled={!counts?.length} onClick={csv}><Icon.download size={16} /></button>}
				</div>
			</div>
			{!shown ? (
				<p class="hint net-note">Reading the network log on every machine…</p>
			) : shown.blocked ? (
				<Blocked parts={shown.parts} q={q} words={words} sandboxOf={sandboxOf} />
			) : (
				<Counts parts={shown.parts} q={q} words={words} sandboxOf={sandboxOf} view={view} setView={setView} open={open} onOpen={setOpen} onReview={() => setBlocked(true)} />
			)}
			{parts && fleetNotes(parts).length > 0 && (
				<ul class="net-notes">
					{fleetNotes(parts).map((n) => (
						<li key={n.text} class="tone-bad">
							{/[.!?]$/.test(n.text) ? n.text : `${n.text}.`}
						</li>
					))}
				</ul>
			)}
			{open && !blocked && <NetDetail dine={dine} row={open} since={Date.now() - SPAN[span].ms} words={words} sandboxOf={sandboxOf} onClose={() => setOpen(null)} />}
		</main>
	);
}

type SandboxOf = (machine: string, ws: string) => Row | undefined;

const EMPTY = "No network calls logged yet. The network audit is off on these machines (DINE_NET_AUDIT=1 turns it on), or no sandbox has made a call in this time.";

/** The sandbox by its repository, with its agent's name under it; its id when the app does not know it. */
function Sandbox({ r, id }: { r: Row | undefined; id: string }) {
	if (!r) return <span class="mono net-id">{id || "unknown"}</span>;
	return (
		<span class="net-sandbox" title={`Sandbox ${id}`}>
			<span class="net-ellip">{title(r)}</span>
			<small class="net-ellip">{subtitle(r)}</small>
		</span>
	);
}

type Group = "pair" | "host" | "sandbox";
type View = { machines: string[]; creds: "any" | "with" | "without"; group: Group; sort: { key: FleetKey; dir: "asc" | "desc" } };

const COLUMNS: { key: FleetKey; label: string; title?: string; num?: boolean }[] = [
	{ key: "sandbox", label: "Sandbox" },
	{ key: "host", label: "Called" },
	{ key: "requests", label: "Requests", title: "HTTP requests dine read", num: true },
	{ key: "blocked", label: "Blocked", title: "Calls refused", num: true },
	{ key: "down", label: "Downloaded", title: "Bytes received" },
	{ key: "credentials", label: "Credential" },
];

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** A column heading that sorts by it: the first press sorts numbers biggest first and words A to Z, the next turns it round. */
function SortHead({ col, sort, onSort }: { col: (typeof COLUMNS)[number]; sort: View["sort"]; onSort: (s: View["sort"]) => void }) {
	const on = sort.key === col.key;
	const next = on ? (sort.dir === "asc" ? "desc" : "asc") : col.num ? "desc" : "asc";
	const Arrow = on ? (sort.dir === "asc" ? Icon.sortUp : Icon.sortDown) : Icon.upDown;
	return (
		<th class={`${col.num ? "num" : ""}${on ? " sorted" : ""}`} aria-sort={on ? (sort.dir === "asc" ? "ascending" : "descending") : "none"} title={col.title}>
			<button type="button" class="net-sort" onClick={() => onSort({ key: col.key, dir: next })}>
				{col.label}
				<Arrow size={13} />
			</button>
		</th>
	);
}

/** The rows the search and filters keep: the table shows them, the CSV holds them. */
function keptRows(all: FleetRow[], q: string, view: View, sandboxOf: SandboxOf) {
	const about = (r: FleetRow) => {
		const s = sandboxOf(r.machine, r.sandbox);
		return s ? `${title(s)} ${subtitle(s)}` : "";
	};
	return filterFleet(all, { q, machines: view.machines, creds: view.creds }, about);
}

const rowKey = (h: { machine: string; sandbox: string; host: string }) => `${h.machine}/${h.sandbox}/${h.host}`;

function Counts({ parts, q, words, sandboxOf, view, setView, open, onOpen, onReview }: { parts: NetPart[]; q: string; words: string; sandboxOf: SandboxOf; view: View; setView: (v: View) => void; open: FleetGroup | null; onOpen: (r: FleetGroup) => void; onReview: () => void }) {
	const all = fleetRows(parts);
	if (all.length === 0) return <p class="hint net-note">{EMPTY}</p>;
	const kept = keptRows(all, q, view, sandboxOf);
	const shown = sortFleet(groupFleet(kept, view.group), view.sort.key, view.sort.dir);
	const t = fleetTotals(kept);
	// Log scale: one huge download would otherwise shrink every other bar to a dot.
	const most = Math.log1p(Math.max(1, ...shown.map((r) => r.down)));
	const set = (v: Partial<View>) => setView({ ...view, ...v });
	return (
		<>
			<dl class="net-sums" aria-label={`Totals ${words}`}>
				<div>
					<dt>Requests</dt>
					<dd>{t.requests.toLocaleString()}</dd>
					<p>{`${plural(t.conns, "connection", "connections")} · ${t.dns.toLocaleString()} DNS`}</p>
				</div>
				<div class={t.blocked ? "bad" : ""}>
					<dt>Blocked</dt>
					<dd>{t.blocked.toLocaleString()}</dd>
					{t.blocked > 0 ? (
						<button type="button" class="net-review" onClick={onReview}>
							Review →
						</button>
					) : (
						<p>Nothing refused</p>
					)}
				</div>
				<div>
					<dt>Traffic</dt>
					<dd>
						{sizeText(t.down).split(" ")[0]} <small>{`${sizeText(t.down).split(" ")[1] ?? ""} down`}</small>
					</dd>
					<p>{`${sizeText(t.up)} up`}</p>
				</div>
				<div>
					<dt>Across</dt>
					<dd>
						{t.sandboxes} <small>{t.sandboxes === 1 ? "sandbox" : "sandboxes"}</small>
					</dd>
					<p>{`to ${plural(t.hosts, "host", "hosts")}`}</p>
				</div>
			</dl>
			{shown.length === 0 ? (
				<p class="hint net-note">
					Nothing matches {q.trim() ? `"${q.trim()}" and ` : ""}these filters {words}.
				</p>
			) : (
				<div class="net-table net-counts scroll" role="region" aria-label="Calls by sandbox and host" tabIndex={0}>
					<table>
						<thead>
							<tr>
								{COLUMNS.map((col) => (
									<SortHead key={col.label} col={col} sort={view.sort} onSort={(sort) => set({ sort })} />
								))}
							</tr>
						</thead>
						<tbody>
							{shown.map((h: FleetGroup) => (
								<tr key={rowKey(h)} class={`net-row${h.blocked ? " has-blocked" : ""}${open && rowKey(open) === rowKey(h) ? " is-open" : ""}`} tabIndex={0} aria-label={`Show the calls of ${h.host || "these hosts"}`} onClick={() => onOpen(h)} onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), onOpen(h))}>
									<td class="net-sbcell">
										<span class="net-sb">
											<span class="net-sb-top">
												<span class="net-ellip">{h.sandbox ? (sandboxOf(h.machine, h.sandbox) ? title(sandboxOf(h.machine, h.sandbox)!) : h.sandbox) : plural(h.sandboxes, "sandbox", "sandboxes")}</span>
												<span class="net-machine-chip">{h.machine || "several"}</span>
											</span>
											{h.sandbox && sandboxOf(h.machine, h.sandbox) && <small class="net-ellip">{subtitle(sandboxOf(h.machine, h.sandbox)!)}</small>}
										</span>
									</td>
									<td class={`net-ellip net-hostcell mono${h.host ? "" : " none"}`} title={h.host}>
										{view.group === "sandbox" && !h.host ? <span class="net-many">{plural(h.hosts, "host", "hosts")}</span> : h.host || "no name"}
									</td>
									<td class="num mono net-reqs">{h.requests.toLocaleString()}</td>
									<td class={`num mono net-blocks${h.blocked ? " net-refused" : " net-zero"}`}>{h.blocked.toLocaleString()}</td>
									<td class="net-down">
										<span class="mono">{sizeText(h.down)}</span>
										<span class="net-bar-track" aria-hidden="true">
											<i style={{ width: `${h.down ? Math.max(4, Math.round((Math.log1p(h.down) / most) * 100)) : 0}%` }} />
										</span>
									</td>
									<td class="net-creds">
										{h.credentials.map((cred) => (
											<span key={cred} class={`net-cred${cred === "claude" || cred === "anthropic" ? " warm" : ""}`}>
												{cred}
											</span>
										))}
									</td>
								</tr>
							))}
						</tbody>
					</table>
				</div>
			)}
		</>
	);
}

function Blocked({ parts, q, words, sandboxOf }: { parts: NetPart[]; q: string; words: string; sandboxOf: SandboxOf }) {
	const all = fleetBlocked(parts);
	if (all.length === 0) return <p class="hint net-note">Nothing was blocked {words}.</p>;
	const shown = matchHost(all, q);
	if (shown.length === 0) return <p class="hint net-note">Nothing to a host matching "{q.trim()}" was blocked {words}.</p>;
	return (
		<>
			<p class="net-count">
				{shown.length} {shown.length === 1 ? "call" : "calls"} blocked {words}
			</p>
			<div class="net-table net-refusals scroll" role="region" aria-label="Blocked calls" tabIndex={0}>
				<table>
					<thead>
						<tr>
							<th>When</th>
							<th>Machine</th>
							<th>Sandbox</th>
							<th>Host</th>
							<th>Address</th>
							<th>Why</th>
						</tr>
					</thead>
					<tbody>
						{shown.map((b, i) => (
							<tr key={`${b.machine}/${b.at_ms}/${i}`}>
								<td class="net-when" title={new Date(b.at_ms).toLocaleString()}>
									{ago(b.at_ms / 1000)}
								</td>
								<td class="net-machine">{b.machine}</td>
								<td class="net-sbcell">
									<Sandbox r={sandboxOf(b.machine, b.sandbox)} id={b.sandbox} />
								</td>
								<td class={`net-ellip net-hostcell${b.host ? "" : " none"}`} title={b.host}>
									{b.host || "no name"}
								</td>
								<td class="mono net-addr">{b.dest}</td>
								<td class="net-why net-refused">{b.detail}</td>
							</tr>
						))}
					</tbody>
				</table>
			</div>
			{parts.some((p) => p.more) && <p class="hint net-note">Showing the newest {LIMIT} from each machine.</p>}
		</>
	);
}

const clock = (ms: number, now: number) => {
	const d = new Date(ms);
	const t = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
	return new Date(now).toDateString() === d.toDateString() ? t : `${d.toLocaleDateString([], { month: "short", day: "numeric" })} ${t}`;
};

/** One row's calls in a panel at the right: when the first and last were made, then each call with its time, newest first. */
function NetDetail({ dine, row, since, words, sandboxOf, onClose }: { dine: Dine; row: FleetGroup; since: number; words: string; sandboxOf: SandboxOf; onClose: () => void }) {
	const [parts, setParts] = useState<NetPart[] | null>(null);
	const id = rowKey(row);
	useEffect(() => {
		let live = true;
		setParts(null);
		const machines = [...dine.states.values()].filter((m) => !row.machine || m.machine.name === row.machine);
		const query: NetQuery = { since_ms: since, limit: LIMIT, ...(row.sandbox ? { sandbox: row.sandbox } : {}), ...(row.host ? { host: row.host } : {}) };
		void Promise.all(machines.map((m) => ask(dine, m, query, false))).then((all) => live && setParts(all.flat()));
		return () => {
			live = false;
		};
	}, [id, since]);
	useEffect(() => {
		const esc = (e: KeyboardEvent) => e.key === "Escape" && !e.defaultPrevented && onClose();
		addEventListener("keydown", esc);
		return () => removeEventListener("keydown", esc);
	}, []);
	const sb = row.sandbox ? sandboxOf(row.machine, row.sandbox) : undefined;
	const now = Date.now();
	const got = parts ? rowCalls(parts, row) : null;
	/** Every call the row counts: requests, connections, lookups and refusals. */
	const counted = row.requests + row.conns + row.dns + row.blocked;
	const where = [row.sandbox ? (sb ? title(sb) : row.sandbox) : plural(row.sandboxes, "sandbox", "sandboxes"), row.machine || "several machines"].join(" on ");
	return (
		<aside class="net-drawer" role="dialog" aria-label={`Calls to ${row.host || "these hosts"}`}>
			<header class="net-drawer-head">
				<div>
					<h2>{row.host || plural(row.hosts, "host", "hosts")}</h2>
					<p>{where}</p>
				</div>
				<button type="button" class="icon-btn" aria-label="Close" title="Close (Esc)" onClick={onClose}>
					<Icon.close size={18} />
				</button>
			</header>
			<dl class="net-drawer-facts">
				<div>
					<dt>First call</dt>
					<dd>{got?.first_ms ? clock(got.first_ms, now) : "…"}</dd>
				</div>
				<div>
					<dt>Last call</dt>
					<dd>{got?.last_ms ? clock(got.last_ms, now) : "…"}</dd>
				</div>
				<div>
					<dt>Requests</dt>
					<dd>{row.requests.toLocaleString()}</dd>
				</div>
				<div class={row.blocked ? "bad" : ""}>
					<dt>Blocked</dt>
					<dd>{row.blocked.toLocaleString()}</dd>
				</div>
				<div>
					<dt>Down</dt>
					<dd>{sizeText(row.down)}</dd>
				</div>
			</dl>
			{!got ? (
				<p class="hint net-note">Reading the calls…</p>
			) : got.calls.length === 0 ? (
				<p class="hint net-note">No single calls were kept {words}, only the counts.</p>
			) : (
				<>
				<p class="net-calls-sum">
					{got.calls.length < counted ? `The ${got.calls.length.toLocaleString()} calls kept of ${counted.toLocaleString()}, newest first` : `All ${plural(got.calls.length, "call", "calls")} ${words}, newest first`}
				</p>
				<ol class="net-calls" aria-label={`Calls ${words}, newest first`}>
					{got.calls.map(({ at_ms, line }, i) => (
						<li key={`${at_ms}-${i}`} class={line.blocked ? "is-refused" : ""}>
							<time dateTime={new Date(at_ms).toISOString()} title={new Date(at_ms).toLocaleString()}>
								{clock(at_ms, now)}
								<small>{ago(at_ms / 1000)}</small>
							</time>
							<span class="net-call-kind">{line.kind}</span>
							<span class="net-call-what">{line.detail}</span>
						</li>
					))}
				</ol>
				</>
			)}
			{parts?.some((p) => p.more) && <p class="hint net-note">Showing the newest {LIMIT}.</p>}
			{parts?.filter((p) => p.error).map((p) => (
				<p key={p.machine} class="hint net-note tone-bad">
					{p.machine} did not answer: {p.error}.
				</p>
			))}
		</aside>
	);
}
