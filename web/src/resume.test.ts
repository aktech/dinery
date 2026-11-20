import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";
import { readArchive } from "./recovery.ts";
import { curlLine, handoffLine, packFileUrl, resumeMachine, resumePlan, secondsLeft } from "./resume.ts";
import type { Request, Response, WorkspaceInfo } from "./types.ts";

const SRC = new URL(".", import.meta.url).pathname;

const ws = (projects: string[], name = "api"): WorkspaceInfo => ({ id: "w1", name, state: "running", detail: null, projects, agents: [], ports: [], policy: {} as WorkspaceInfo["policy"], browser_port: null });

test("with one project the pack downloads under the sandbox's name and the commands name no project", () => {
	const p = resumePlan(ws(["api"]), "api", null);
	assert.equal(p.file, "dine-resume-api.sh");
	assert.equal(p.script, "sh ~/Downloads/dine-resume-api.sh");
	assert.equal(p.cli, "dine pull w1");
	assert.deepEqual(p.request(0), { op: "work_pack", workspace: "w1", offset: 0 });
});

test("with several projects the file, the command and the request name the chosen one", () => {
	const p = resumePlan(ws(["api", "web"], "my sandbox"), "web", null);
	assert.equal(p.file, "dine-resume-my-sandbox-web.sh");
	assert.equal(p.script, "sh ~/Downloads/dine-resume-my-sandbox-web.sh");
	assert.equal(p.cli, "dine pull w1 web");
	assert.deepEqual(p.request(4), { op: "work_pack", workspace: "w1", project: "web", offset: 4 });
});

test("a sandbox on another machine of the fleet is pulled with --on that machine, quoted when it has spaces", () => {
	assert.equal(resumePlan(ws(["api"]), "api", "machine-a").cli, "dine pull w1 --on machine-a");
	assert.equal(resumePlan(ws(["api", "web"]), "api", "Alice's box").cli, `dine pull w1 api --on 'Alice'\\''s box'`);
});

test("--on is named only when the fleet has more than one machine", () => {
	assert.equal(resumeMachine(1, "machine-a"), null);
	assert.equal(resumeMachine(2, "machine-a"), "machine-a");
});

test("the pack's pieces are asked for with the chosen project and joined into one script", async () => {
	const whole = new TextEncoder().encode("#!/bin/sh\necho resume\n");
	const asked: Request[] = [];
	const p = resumePlan(ws(["api", "web"]), "web", null);
	const bytes = await readArchive(async (offset): Promise<Response> => {
		const req = p.request(offset);
		asked.push(req);
		const piece = whole.slice(offset, offset + 8);
		return { result: "profile_blob", data: btoa(String.fromCharCode(...piece)), size: whole.length };
	});
	assert.equal(new TextDecoder().decode(bytes), "#!/bin/sh\necho resume\n");
	assert.deepEqual(
		asked.map((r) => (r.op === "work_pack" ? [r.project, r.offset] : null)),
		[
			["web", 0],
			["web", 8],
			["web", 16],
		],
	);
});

test("a link for the pack names the sandbox's machine, and the project only when there are several", () => {
	assert.deepEqual(resumePlan(ws(["api"]), "api", null).link("m1"), { op: "pack_link", machine: "m1", workspace: "w1" });
	assert.deepEqual(resumePlan(ws(["api", "web"]), "web", null).link("m1"), { op: "pack_link", machine: "m1", workspace: "w1", project: "web" });
});

test("the one line pipes the link into sh, and --stash rides after sh -s --", () => {
	const url = "https://dine.example.org/handoff/ABCD2345";
	assert.equal(curlLine(url), "curl -fsSL https://dine.example.org/handoff/ABCD2345 | sh");
	assert.equal(curlLine(url, true), "curl -fsSL https://dine.example.org/handoff/ABCD2345 | sh -s -- --stash");
	// Anything the shell would read as more than the address is quoted.
	assert.equal(curlLine("https://dine.example.org/handoff/a b;c"), "curl -fsSL 'https://dine.example.org/handoff/a b;c' | sh");
});

test("the handoff line fetches the script from the app's own origin", () => {
	assert.equal(handoffLine("https://dine.example.org"), "curl -fsSL https://dine.example.org/handoff | sh");
	assert.equal(handoffLine("https://dine.example.org/"), "curl -fsSL https://dine.example.org/handoff | sh");
});

test("the raw pack is the link's /pack", () => {
	assert.equal(packFileUrl("https://dine.example.org/handoff/ABCD2345"), "https://dine.example.org/handoff/ABCD2345/pack");
	assert.equal(packFileUrl("https://dine.example.org/handoff/ABCD2345/"), "https://dine.example.org/handoff/ABCD2345/pack");
});

test("a link is good until expires_secs after it was made, and says how long is left", () => {
	assert.equal(secondsLeft(1_000, 300, 1_000), 300);
	assert.equal(secondsLeft(1_000, 300, 1_000 + 299_400), 1);
	assert.equal(secondsLeft(1_000, 300, 1_000 + 300_000), 0);
	assert.equal(secondsLeft(1_000, 300, 1_000 + 900_000), 0);
});

async function render(body: string): Promise<Record<string, string>> {
	const out = await build({
		stdin: { contents: `import { renderToString as r } from "preact-render-to-string";\nimport { ResumePanel } from "./resume-view";\nexport default {${body}};`, resolveDir: SRC, loader: "tsx" },
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		jsx: "automatic",
		jsxImportSource: "preact",
		loader: { ".woff2": "empty", ".woff": "empty", ".css": "empty" },
		logLevel: "silent",
	});
	const mod = await import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);
	return mod.default;
}

const ROW = (projects: string[]) => `{ machine: { id: "m1", name: "machine-a", relay: "" }, workspace: { id: "w1", name: "api", state: "running", detail: null, projects: ${JSON.stringify(projects)}, agents: [], ports: [], policy: {}, browser_port: null }, agent: { id: "w1:0", harness: { kind: "claude" }, prompt: null, status: { state: "idle" } } }`;
const DINE = (machines: number) => `{ states: new Map(Array.from({ length: ${machines} }, (_, i) => [String(i), {}])), request: async () => ({ result: "ok" }) }`;

test("the panel offers a project choice only with several projects, and shows both commands", async () => {
	const { one, several } = await render(`one: r(<ResumePanel dine={${DINE(1)}} row={${ROW(["api"])}} />), several: r(<ResumePanel dine={${DINE(2)}} row={${ROW(["api", "web"])}} />)`);
	const text = (html: string) => html.replace(/<[^>]+>/g, "");
	assert.doesNotMatch(one, /role="radiogroup"/);
	assert.match(text(one), /sh ~\/Downloads\/dine-resume-api\.sh/);
	assert.match(text(one), /dine pull w1(?! --on)/);
	assert.match(several, /role="radiogroup"[^>]*aria-label="Project"/);
	assert.match(text(several), /sh ~\/Downloads\/dine-resume-api-api\.sh/);
	assert.match(text(several), /dine pull w1 api --on machine-a/);
});

test("reached through its website, the panel leaves out the Downloads line and keeps the CLI line", async () => {
	const { html } = await render(`html: r(<ResumePanel dine={{ ...${DINE(1)}, gateway: "dine.example.org" }} row={${ROW(["api"])}} />)`);
	const text = html.replace(/<[^>]+>/g, "");
	assert.doesNotMatch(text, /~\/Downloads/);
	assert.match(text, /dine pull w1/);
	assert.match(text, /Download the pack/);
});
