import { test } from "node:test";
import assert from "node:assert/strict";
import { ago, groupFiles, parseDiff, pushState, sentence, splitIndent, splitPath } from "./changes-view.ts";
import type { FileStatus } from "./types.ts";

const INVOICE = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -12,3 +12,4 @@ pub struct Invoice {\n a\n-b\n+B\n+C\n d\n@@ -40,2 +41,2 @@ impl Invoice {\n-e\n+E\n";

test("diff rows carry old and new line numbers counted from each hunk header", () => {
	const rows = parseDiff(INVOICE).rows.filter((r) => r.kind !== "hunk");
	assert.deepEqual(
		rows.map((r) => (r.kind === "note" ? null : [r.kind, r.old, r.new, r.text])),
		[
			["same", 12, 12, "a"],
			["del", 13, null, "b"],
			["add", null, 13, "B"],
			["add", null, 14, "C"],
			["same", 14, 15, "d"],
			["del", 40, null, "e"],
			["add", null, 41, "E"],
		],
	);
});

test("each hunk says how many unchanged lines come before it", () => {
	const hunks = parseDiff(INVOICE).rows.filter((r) => r.kind === "hunk");
	assert.deepEqual(
		hunks.map((h) => (h.kind === "hunk" ? [h.skipped, h.context] : null)),
		[
			[11, "pub struct Invoice {"],
			[25, "impl Invoice {"],
		],
	);
});

test("a cut-short diff is flagged and its marker is not shown as a code line", () => {
	const d = parseDiff("@@ -1 +1,2 @@\n+x\n+y\n\n[diff cut short]\n");
	assert.equal(d.cut, true);
	assert.deepEqual(d.rows.at(-1), { kind: "add", old: null, new: 2, text: "y" });
	assert.equal(parseDiff(INVOICE).cut, false);
});

test("a diff without line changes still says what changed: binary, rename or mode", () => {
	const bin = parseDiff("diff --git a/logo.png b/logo.png\nindex 1..2 100644\nBinary files a/logo.png and b/logo.png differ\n");
	assert.equal(bin.binary, true);
	assert.deepEqual(bin.rows, []);
	const ren = parseDiff("diff --git a/old.rs b/new.rs\nsimilarity index 92%\nrename from src/old.rs\nrename to src/new.rs\n@@ -1 +1 @@\n-a\n+b\n");
	assert.deepEqual(ren.renamed, { from: "src/old.rs", to: "src/new.rs", similarity: 92 });
	assert.equal(ren.binary, false);
	const mode = parseDiff("diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n");
	assert.deepEqual(mode.mode, { from: "100644", to: "100755" });
	assert.equal(parseDiff(INVOICE).renamed, null);
	assert.equal(parseDiff(INVOICE).mode, null);
});

test("a changed line marks the words that changed against the line it replaced", () => {
	const d = parseDiff("@@ -1,2 +1,2 @@\n-    pub amount: f64,\n-    pub tax: f64,\n+    pub amount: Money,\n+    pub tax: Money,\n");
	const segs = d.rows.map((r) => (r.kind === "add" || r.kind === "del" ? r.segs : undefined));
	assert.deepEqual(segs[1], [
		{ text: "    pub amount: ", changed: false },
		{ text: "f64", changed: true },
		{ text: ",", changed: false },
	]);
	assert.deepEqual(segs[3], [
		{ text: "    pub amount: ", changed: false },
		{ text: "Money", changed: true },
		{ text: ",", changed: false },
	]);
	assert.deepEqual(segs[4]?.map((s) => s.text), ["    pub tax: ", "Money", ","]);
});

test("a renamed word in a short line is still marked", () => {
	const d = parseDiff("@@ -1 +1 @@\n-impl Money {\n+impl Amount {\n");
	const del = d.rows[1];
	assert.deepEqual(del.kind === "del" ? del.segs?.filter((s) => s.changed).map((s) => s.text) : null, ["Money"]);
});

test("lines with little in common, or with no partner, get no word marks", () => {
	const d = parseDiff("@@ -1,2 +1,1 @@\n-let total = a + b;\n-x\n+fn render(view: &View) {}\n");
	assert.deepEqual(
		d.rows.map((r) => (r.kind === "add" || r.kind === "del" ? r.segs : "-")),
		["-", undefined, undefined, undefined],
	);
});

test("conflict markers in a file are flagged so they stand out", () => {
	const d = parseDiff("@@ -1,1 +1,5 @@\n+<<<<<<< HEAD\n+ours\n+=======\n+theirs\n+>>>>>>> feature\n");
	assert.deepEqual(
		d.rows.map((r) => r.kind === "add" && r.conflict === true),
		[false, true, false, true, false, true],
	);
	assert.equal(d.conflicts, 1);
	assert.equal(parseDiff(INVOICE).conflicts, 0);
});

const file = (path: string, status: FileStatus = "modified") => ({ path, status, from: null, added: 1, removed: 0 });

test("a few changed files are one list, with conflicts pulled out first", () => {
	const groups = groupFiles([file("src/b.rs"), file("README.md"), file("src/a.rs", "conflicted")]);
	assert.deepEqual(
		groups.map((g) => [g.title, g.files.map((f) => f.path)]),
		[
			["Conflicts", ["src/a.rs"]],
			[null, ["README.md", "src/b.rs"]],
		],
	);
});

test("many changed files are grouped by folder, top level first", () => {
	const paths = ["web/app.ts", "src/b.rs", "Cargo.toml", "src/a.rs", "web/index.html", "docs/guide.md"];
	const groups = groupFiles(paths.map((p) => file(p)));
	assert.deepEqual(
		groups.map((g) => [g.title, g.files.map((f) => f.path)]),
		[
			["", ["Cargo.toml"]],
			["docs/", ["docs/guide.md"]],
			["src/", ["src/a.rs", "src/b.rs"]],
			["web/", ["web/app.ts", "web/index.html"]],
		],
	);
});

test("a code line splits into its indentation and the rest, so wrapped text hangs under the code", () => {
	assert.deepEqual(splitIndent({ text: "\t  let x = 1;" }), ["\t  ", [{ text: "let x = 1;", changed: false }]]);
	const segs = [
		{ text: "    pub amount: ", changed: false },
		{ text: "f64", changed: true },
	];
	assert.deepEqual(splitIndent({ text: "    pub amount: f64", segs }), [
		"    ",
		[
			{ text: "pub amount: ", changed: false },
			{ text: "f64", changed: true },
		],
	]);
	assert.deepEqual(splitIndent({ text: "    " }), ["    ", []]);
});

test("a missing newline at the end of a file becomes a note", () => {
	const d = parseDiff("@@ -1 +1 @@\n-a\n\\ No newline at end of file\n+a\n");
	assert.deepEqual(
		d.rows.map((r) => r.kind),
		["hunk", "del", "note", "add"],
	);
});

test("times read as a person would say them", () => {
	const now = 1_000_000;
	assert.equal(ago(now - 20, now), "just now");
	assert.equal(ago(now - 5 * 60, now), "5 min ago");
	assert.equal(ago(now - 3 * 3600, now), "3 h ago");
	assert.equal(ago(now - 2 * 86400, now), "2 days ago");
	assert.match(ago(Date.UTC(2012, 2, 6) / 1000, Date.UTC(2026, 10, 22) / 1000), /2012/, "older than a month shows the date");
});

test("push status says where the branch stands and what to run next", () => {
	const base = { branch: "main", upstream: "origin/main", ahead: 0, behind: 0, commits: [] as { pushed: boolean }[] };
	assert.deepEqual(pushState(base), { title: "Pushed", detail: "Up to date with origin/main.", tone: "ok", command: null });
	assert.deepEqual(pushState({ ...base, ahead: 1 }), {
		title: "1 commit to push",
		detail: "Only in this sandbox until pushed.",
		tone: "warn",
		command: "git push",
	});
	assert.deepEqual(pushState({ ...base, ahead: 3, behind: 2 }), {
		title: "3 to push, 2 to pull",
		detail: "origin/main has 2 commits this branch does not. Pull them in first, then push.",
		tone: "warn",
		command: "git pull --rebase",
	});
	assert.deepEqual(pushState({ ...base, behind: 2 }), { title: "2 new commits on origin/main", detail: "This branch is behind. Pull to catch up.", tone: "info", command: "git pull" });
	assert.deepEqual(pushState({ ...base, upstream: null, commits: [{ pushed: false }, { pushed: false }] }), {
		title: "Only in this sandbox",
		detail: "main is on no remote yet. Push it to keep its 2 commits.",
		tone: "warn",
		command: "git push -u origin HEAD",
	});
	assert.deepEqual(pushState({ ...base, branch: null, upstream: null }), {
		title: "Not on a branch",
		detail: "Commits made here belong to no branch. Ask the agent to create one, then push it.",
		tone: "warn",
		command: null,
	});
});

test("push status asks for conflicts to be resolved before anything is pushed", () => {
	const base = { branch: "main", upstream: "origin/main", ahead: 1, behind: 0, commits: [{ pushed: false }] };
	const files = [{ status: "conflicted" }, { status: "modified" }, { status: "conflicted" }];
	assert.deepEqual(pushState({ ...base, files }), {
		title: "Resolve 2 conflicts before pushing",
		detail: "Ask the agent to resolve them, or edit the files in the terminal.",
		tone: "needs",
		command: null,
	});
	assert.deepEqual(pushState({ ...base, files: [{ status: "conflicted" }] }).title, "Resolve 1 conflict before pushing");
	assert.equal(pushState({ ...base, files: [{ status: "modified" }] }).title, "1 commit to push");
});

test("an error from the server reads as a sentence", () => {
	assert.equal(sentence("the sandbox is stopped; start it to read its changes"), "The sandbox is stopped; start it to read its changes.");
	assert.equal(sentence("Git failed."), "Git failed.");
	assert.equal(sentence("  timed out after 10 s \n"), "Timed out after 10 s.");
});

test("paths split into folder and file name", () => {
	assert.deepEqual(splitPath("src/app/main.ts"), ["src/app/", "main.ts"]);
	assert.deepEqual(splitPath("README"), ["", "README"]);
});
