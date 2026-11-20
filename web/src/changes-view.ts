// Pure helpers for the Changes screen: parsing diffs, push status, grouping
// files, times.

/** A piece of a changed line; `changed` marks words that differ from its partner line. */
export type Seg = { text: string; changed: boolean };

/** A line of code: added, removed or unchanged, with its line number before and after. */
export type CodeRow = { kind: "add" | "del" | "same"; old: number | null; new: number | null; text: string; segs?: Seg[]; conflict?: true };

export type DiffRow = { kind: "hunk"; old: number; new: number; context: string; skipped: number } | CodeRow | { kind: "note"; text: string };

export interface ParsedDiff {
	rows: DiffRow[];
	/** The server cut the diff at its size limit. */
	cut: boolean;
	binary: boolean;
	renamed: { from: string; to: string; similarity: number } | null;
	mode: { from: string; to: string } | null;
	/** Conflict blocks (<<<<<<< markers) left in the file. */
	conflicts: number;
}

const CONFLICT = /^(<{7} |={7}$|>{7} )/;

const CUT = "[diff cut short]";

const HUNK = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@ ?(.*)$/;

/** A unified diff as rows with line numbers taken from the hunk headers. */
export function parseDiff(text: string): ParsedDiff {
	const rows: DiffRow[] = [];
	let old = 0;
	let neu = 0;
	let inHunk = false;
	let inFile = false;
	let binary = false;
	let conflicts = 0;
	let similarity = 0;
	let from: string | null = null;
	let to: string | null = null;
	let oldMode: string | null = null;
	let newMode: string | null = null;
	let lines = text.replace(/\n$/, "").split("\n");
	const cut = lines.at(-1) === CUT;
	if (cut) {
		lines = lines.slice(0, -1);
		// The marker follows a newline of its own; a cut at a line end leaves an empty line.
		if (lines.at(-1) === "") lines = lines.slice(0, -1);
	}
	for (const t of lines) {
		const h = HUNK.exec(t);
		if (h) {
			inHunk = true;
			const start = Number(h[1]);
			// Lines between the end of the last hunk (or the top) and this one.
			const skipped = Math.max(0, start - (inFile ? old : 1));
			old = start;
			neu = Number(h[2]);
			inFile = true;
			rows.push({ kind: "hunk", old, new: neu, context: h[3], skipped });
			continue;
		}
		if (t.startsWith("diff ")) inHunk = inFile = false;
		if (!inHunk) {
			const [key, value] = meta(t);
			if (key === "Binary files") binary = true;
			else if (key === "similarity index") similarity = parseInt(value);
			else if (key === "rename from") from = value;
			else if (key === "rename to") to = value;
			else if (key === "old mode") oldMode = value;
			else if (key === "new mode") newMode = value;
			continue;
		}
		const body = t.slice(1);
		if (t.startsWith("\\")) rows.push({ kind: "note", text: "No newline at end of file" });
		else if (t.startsWith("+") && CONFLICT.test(body)) {
			if (body.startsWith("<")) conflicts++;
			rows.push({ kind: "add", old: null, new: neu++, text: body, conflict: true });
		} else if (t.startsWith("+")) rows.push({ kind: "add", old: null, new: neu++, text: body });
		else if (t.startsWith("-")) rows.push({ kind: "del", old: old++, new: null, text: body });
		else rows.push({ kind: "same", old: old++, new: neu++, text: body });
	}
	markWords(rows);
	return {
		rows,
		cut,
		binary,
		renamed: from !== null && to !== null ? { from, to, similarity } : null,
		mode: oldMode !== null && newMode !== null ? { from: oldMode, to: newMode } : null,
		conflicts,
	};
}

/** Pairs each run of removed lines with the added lines right after it, line by line, and marks the words that changed. */
function markWords(rows: DiffRow[]) {
	for (let i = 0; i < rows.length; ) {
		let d = i;
		while (rows[d]?.kind === "del") d++;
		let a = d;
		while (rows[a]?.kind === "add") a++;
		for (let k = 0; k < Math.min(d - i, a - d); k++) {
			const del = rows[i + k] as CodeRow;
			const add = rows[d + k] as CodeRow;
			const w = wordDiff(del.text, add.text);
			if (w) [del.segs, add.segs] = w;
		}
		i = Math.max(a, i + 1);
	}
}

const TOKEN = /\w+|\s+|[^\w\s]/g;
/** Above this many token pairs a line pair is not compared (the table grows as their product). */
const MAX_PAIRS = 250_000;

/** The words that differ between two lines, or null when the lines are too different (or too long) for marks to help. */
export function wordDiff(a: string, b: string): [Seg[], Seg[]] | null {
	const x = a.match(TOKEN) ?? [];
	const y = b.match(TOKEN) ?? [];
	const n = x.length;
	const m = y.length;
	if (n * m > MAX_PAIRS || n === 0 || m === 0) return null;
	// Longest common subsequence of tokens, filled from the end.
	const w = m + 1;
	const t = new Uint16Array((n + 1) * w);
	for (let i = n - 1; i >= 0; i--)
		for (let j = m - 1; j >= 0; j--) t[i * w + j] = x[i] === y[j] ? t[(i + 1) * w + j + 1] + 1 : Math.max(t[(i + 1) * w + j], t[i * w + j + 1]);
	const sa: Seg[] = [];
	const sb: Seg[] = [];
	const push = (segs: Seg[], text: string, changed: boolean) => {
		const last = segs.at(-1);
		if (last && last.changed === changed) last.text += text;
		else segs.push({ text, changed });
	};
	let common = 0;
	let i = 0;
	let j = 0;
	while (i < n || j < m) {
		if (i < n && j < m && x[i] === y[j]) {
			common += x[i].replace(/\s/g, "").length;
			push(sa, x[i++], false);
			push(sb, y[j++], false);
		} else if (j < m && (i === n || t[i * w + j + 1] >= t[(i + 1) * w + j])) push(sb, y[j++], true);
		else push(sa, x[i++], true);
	}
	const visible = Math.max(a.replace(/\s/g, "").length, b.replace(/\s/g, "").length);
	// Under 40% in common, marks would cover nearly everything and help nobody.
	return common * 5 >= visible * 2 ? [sa, sb] : null;
}

/** A line's leading whitespace, and the rest of it as pieces (its word marks, or one plain piece). */
export function splitIndent(line: { text: string; segs?: Seg[] }): [string, Seg[]] {
	const indent = /^\s*/.exec(line.text)![0];
	let skip = indent.length;
	const rest: Seg[] = [];
	for (const s of line.segs ?? [{ text: line.text, changed: false }]) {
		const cut = Math.min(skip, s.text.length);
		skip -= cut;
		if (cut < s.text.length) rest.push({ text: s.text.slice(cut), changed: s.changed });
	}
	return [indent, rest];
}

const META = ["Binary files", "similarity index", "rename from", "rename to", "old mode", "new mode"];

/** A git extended header line as its key and value. */
function meta(line: string): [string, string] {
	const key = META.find((k) => line.startsWith(`${k} `));
	return key ? [key, line.slice(key.length + 1)] : ["", ""];
}

export function ago(time: number, now = Date.now() / 1000): string {
	const s = Math.max(0, now - time);
	if (s < 60) return "just now";
	if (s < 3600) return `${Math.floor(s / 60)} min ago`;
	if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
	const d = Math.floor(s / 86400);
	if (d > 30) return new Date(time * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
	return d === 1 ? "yesterday" : `${d} days ago`;
}

/** A message from the server as a sentence: capital first letter, full stop at the end. */
export function sentence(text: string): string {
	const t = text.trim();
	return t ? `${t[0].toUpperCase()}${t.slice(1)}${/[.!?]$/.test(t) ? "" : "."}` : t;
}

export const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export type PushState = { title: string; detail: string; tone: "ok" | "warn" | "info" | "needs"; command: string | null };

/** Where a branch stands against its remote, and the command that moves it on. */
export function pushState(p: { branch: string | null; upstream: string | null; ahead: number; behind: number; commits: { pushed: boolean }[]; files?: { status: string }[] }): PushState {
	const conflicts = p.files?.filter((f) => f.status === "conflicted").length ?? 0;
	if (conflicts > 0)
		return {
			title: `Resolve ${plural(conflicts, "conflict", "conflicts")} before pushing`,
			detail: conflicts === 1 ? "Ask the agent to resolve it, or edit the file in the terminal." : "Ask the agent to resolve them, or edit the files in the terminal.",
			tone: "needs",
			command: null,
		};
	if (!p.branch) return { title: "Not on a branch", detail: "Commits made here belong to no branch. Ask the agent to create one, then push it.", tone: "warn", command: null };
	if (!p.upstream) {
		const n = p.commits.filter((c) => !c.pushed).length;
		const keep = n > 0 ? ` Push it to keep its ${plural(n, "commit", "commits")}.` : "";
		return { title: "Only in this sandbox", detail: `${p.branch} is on no remote yet.${keep}`, tone: "warn", command: "git push -u origin HEAD" };
	}
	if (p.ahead > 0 && p.behind > 0)
		return {
			title: `${p.ahead} to push, ${p.behind} to pull`,
			detail: `${p.upstream} has ${plural(p.behind, "commit", "commits")} this branch does not. Pull them in first, then push.`,
			tone: "warn",
			command: "git pull --rebase",
		};
	if (p.ahead > 0)
		return {
			title: `${plural(p.ahead, "commit", "commits")} to push`,
			detail: "Only in this sandbox until pushed.",
			tone: "warn",
			command: "git push",
		};
	if (p.behind > 0) return { title: `${plural(p.behind, "new commit", "new commits")} on ${p.upstream}`, detail: "This branch is behind. Pull to catch up.", tone: "info", command: "git pull" };
	return { title: "Pushed", detail: `Up to date with ${p.upstream}.`, tone: "ok", command: null };
}

export function splitPath(path: string): [string, string] {
	const i = path.lastIndexOf("/");
	return [path.slice(0, i + 1), path.slice(i + 1)];
}

type FileLike = { path: string; status: string };
export type FileGroup<F> = { title: string | null; files: F[] };

/** Up to this many files read best as one list; more are grouped by folder. */
const FLAT = 5;

/**
 * Changed files in the order to read them: conflicts first (they need you),
 * then the rest, as one list when there are few and by folder when there are many.
 * A group's title is "Conflicts", a folder ("" for the top level) or null for the plain list.
 */
export function groupFiles<F extends FileLike>(files: F[]): FileGroup<F>[] {
	const byPath = (a: F, b: F) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
	const conflicts = files.filter((f) => f.status === "conflicted").sort(byPath);
	const rest = files.filter((f) => f.status !== "conflicted").sort(byPath);
	const groups: FileGroup<F>[] = conflicts.length ? [{ title: "Conflicts", files: conflicts }] : [];
	if (rest.length <= FLAT) return rest.length ? [...groups, { title: null, files: rest }] : groups;
	const folders = new Map<string, F[]>();
	for (const f of rest) {
		const dir = splitPath(f.path)[0];
		folders.set(dir, [...(folders.get(dir) ?? []), f]);
	}
	const dirs = [...folders.keys()].sort((a, b) => (a === "" ? -1 : b === "" ? 1 : a < b ? -1 : 1));
	return [...groups, ...dirs.map((d) => ({ title: d, files: folders.get(d)! }))];
}
