// The side panel's Audit tab: every request the machine made for this
// sandbox with a credential it never holds (a cluster, a cloud account),
// and every one it refused, newest first.

import { useEffect, useState } from "preact/hooks";
import { ago, sentence } from "./changes-view";
import type { Dine } from "./dine";
import { auditLine } from "./kube-view";
import { auditKind } from "./logos/kinds";
import { ServiceLogo } from "./logos/logo";
import type { Row } from "./model";
import type { AuditEntry } from "./types";
import "./audit.css";

export function AuditPane({ dine, row }: { dine: Dine; row: Row }) {
	const [entries, setEntries] = useState<AuditEntry[] | null>(null);
	const [error, setError] = useState<string | null>(null);
	const ws = row.workspace.id;
	useEffect(() => {
		let live = true;
		const load = () =>
			dine
				.request(row.machine, { op: "sandbox_audit", workspace: ws })
				.then((r) => {
					if (r.result !== "audit") throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
					if (live) (setEntries(r.entries), setError(null));
				})
				.catch((e) => live && setError(e instanceof Error ? e.message : String(e)));
		void load();
		const t = setInterval(() => document.visibilityState === "visible" && void load(), 5000);
		return () => {
			live = false;
			clearInterval(t);
		};
	}, [ws, row.machine.id]);

	if (error && !entries) return <p class="pane-note error-text" role="alert">{sentence(error)}</p>;
	if (!entries) return <p class="pane-note">Reading the audit log…</p>;
	if (entries.length === 0) return <p class="pane-note">No requests yet. Requests this sandbox makes to its clusters through {row.machine.name} show here, refused ones included.</p>;
	const refused = entries.filter((e) => e.refused).length;
	return (
		<div class="audit-pane">
			<p class="pane-sum">
				<strong>
					{entries.length} {entries.length === 1 ? "request" : "requests"}
				</strong>
				{refused > 0 && <span class="audit-refused">{refused} refused</span>}
			</p>
			<ul class="audit-list">
				{[...entries].reverse().map((e, i) => (
					<li key={`${e.at}-${i}`} class={e.refused ? "is-refused" : ""} title={e.path}>
						<span class="audit-mark"><ServiceLogo kind={auditKind(e.service)} size={14} /></span>
						<span class="audit-what">
							{auditLine(e)}
							<small>
								{e.credential} · {ago(e.at)}
							</small>
						</span>
					</li>
				))}
			</ul>
		</div>
	);
}
