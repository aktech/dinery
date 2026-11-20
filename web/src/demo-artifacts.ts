// Published documents in the demo: the first machine keeps a Markdown
// report and an HTML page (already sanitised, as a machine sends it).

import type { Artifact, Request, Response } from "./types";

const REPORT = `# Billing migration report

The billing tables moved to the new schema on **staging**.

## What changed

| Table | Rows | Time |
|---|---:|---:|
| invoices | 1,204 | 4.1 s |
| payments | 3,877 | 9.8 s |

- Foreign keys checked: 0 orphans.
- Rollback script: \`migrations/0042_down.sql\`.

\`\`\`sql
ALTER TABLE invoices ADD COLUMN currency text NOT NULL DEFAULT 'GBP';
\`\`\`

> Production is not touched until you approve.
`;

const PAGE = `<h1>Weekly dependency audit</h1><p style="text-align:center">3 packages need an update.</p><table><thead><tr><th>Package</th><th>From</th><th>To</th></tr></thead><tbody><tr><td>left-pad</td><td>1.2.0</td><td>1.3.0</td></tr><tr><td>tiny-glob</td><td>0.2.8</td><td>0.2.9</td></tr></tbody></table><p>See <a href="https://example.com/audit" target="_blank" rel="noopener noreferrer">the full audit</a>.</p>`;

let kept: { a: Artifact; body: string }[] | null = null;

function seed(): { a: Artifact; body: string }[] {
	const now = Date.now();
	const doc = (id: string, title: string, format: Artifact["format"], body: string, ago: number): { a: Artifact; body: string } => ({
		a: { id, title, format, size: body.length, created_ms: now - ago * 60_000, workspace: "a1b2c3d4", agent: "a1b2c3d4:0", agent_title: "Migrate the billing tables", owner: null },
		body,
	});
	return [doc("0a1b2c3d4e5f6071", "Billing migration report", "markdown", REPORT, 8), doc("1b2c3d4e5f607182", "Weekly dependency audit", "html", PAGE, 95)];
}

/** The reply to an artifact request on `machine` (the first one keeps them), or null for other requests. */
export function demoArtifacts(req: Request, first: boolean): Response | null {
	if (req.op !== "artifact_list" && req.op !== "artifact_get" && req.op !== "artifact_read" && req.op !== "artifact_delete") return null;
	if (!first) return req.op === "artifact_list" ? { result: "artifacts", artifacts: [] } : { result: "error", message: "no such document" };
	kept ??= seed();
	if (req.op === "artifact_list") return { result: "artifacts", artifacts: kept.map((k) => k.a) };
	const k = kept.find((x) => x.a.id === req.id);
	if (!k) return { result: "error", message: "no such document" };
	if (req.op === "artifact_delete") {
		kept = kept.filter((x) => x !== k);
		return { result: "ok" };
	}
	if (req.op === "artifact_read") {
		const bytes = new TextEncoder().encode(k.body);
		const piece = bytes.subarray(req.offset, req.offset + (2 << 20));
		return { result: "artifact_bytes", data: btoa(Array.from(piece, (b) => String.fromCharCode(b)).join("")), size: bytes.length, version: "demo" };
	}
	return { result: "artifact", artifact: k.a, body: k.body };
}
