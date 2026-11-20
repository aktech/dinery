// What the command bar's ask shows while it works: each real step (reading
// the credentials, looking up repositories, asking the model on a machine),
// and each field of the answer as the model decides it, checked against what
// exists the same way the form will be (intent.proposalOf).

import { proposalOf, reachLabel, type Known } from "./intent.ts";
import { credLabel } from "./cred-identity.ts";
import { whenText } from "./proposal-forms.ts";
import type { ProposeStep } from "./types";

export interface Step {
	key: string;
	label: string;
	state: "doing" | "done" | "failed";
	/** When it began, ms. */
	at: number;
	/** How long it took, ms, once it ended. */
	took?: number;
	/** What it found ("12"), or why it failed. */
	detail?: string;
}

export interface Progress {
	steps: Step[];
	/** The answer's fields so far, in the order the model gave them. */
	fields?: [string, unknown][];
}

const put = (p: Progress, key: string, f: (s: Step) => Step): Progress => ({ ...p, steps: p.steps.map((s) => (s.key === key ? f(s) : s)) });

export function begin(p: Progress, key: string, label: string, at: number): Progress {
	return { ...p, steps: [...p.steps.filter((s) => s.key !== key), { key, label, state: "doing", at }] };
}

export function end(p: Progress, key: string, at: number, detail?: string): Progress {
	return put(p, key, (s) => ({ ...s, state: "done", took: at - s.at, ...(detail === undefined ? {} : { detail }) }));
}

export function fail(p: Progress, key: string, at: number, why: string): Progress {
	return put(p, key, (s) => ({ ...s, state: "failed", took: at - s.at, detail: why }));
}

/** A step the machine reported (`ProposeStep`). */
export function fromMachine(p: Progress, step: ProposeStep, at: number): Progress {
	switch (step.kind) {
		case "asking":
			return begin(end(p, "send", at), "model", `Asking ${step.model} on ${step.machine}`, at);
		case "answering":
			return put(p, "model", (s) => ({ ...s, detail: "answering" }));
		case "field": {
			const fields = p.fields ?? [];
			const i = fields.findIndex(([n]) => n === step.name);
			return { ...p, fields: i < 0 ? [...fields, [step.name, step.value]] : fields.map((f, j) => (j === i ? [step.name, step.value] : f)) };
		}
	}
}

/** The step still running and for how long, or null. */
export function slowest(p: Progress, now: number): { key: string; ms: number } | null {
	const s = p.steps.find((x) => x.state === "doing");
	return s ? { key: s.key, ms: now - s.at } : null;
}

/** One decided field, as it will fill the form. `field` is the answer's field it came from. */
export interface Line {
	field: string;
	label: string;
	value: string;
}

const KIND: Record<string, string> = {
	start_agent: "New agent",
	start_workflow: "Start a workflow",
	create_workflow: "New workflow",
	create_schedule: "New schedule",
	open_page: "Open a page",
};

const short = (url: string) => url.replace(/^https?:\/\/github\.com\//, "").replace(/^https?:\/\//, "");

/** What `fields` decide so far, checked against `k`, in the order they came, then what was not found. */
export function decided(fields: [string, unknown][], k: Known): Line[] {
	if (!fields.length) return [];
	const answer = Object.fromEntries(fields);
	const kind = answer.kind;
	if (kind === "none") return [{ field: "kind", label: "Sets up", value: "Nothing dine can set up" }];
	// Checked as a new workflow, the kind that keeps every field, whatever the kind is.
	const p = proposalOf({ ...answer, kind: "create_workflow" }, k);
	const f = p.fill;
	const name = (id: string, l: { id: string; name: string }[]) => l.find((x) => x.id === id)?.name ?? id;
	const line = (field: string): Line | null => {
		const v = (label: string, value: string | undefined | null) => (value ? { field, label, value } : null);
		switch (field) {
			case "kind":
				return v("Sets up", KIND[String(kind)]);
			case "name":
				return v("Name", f.name);
			case "prompt":
				return v("Task", f.prompt);
			case "repos":
				return v(f.repos.length > 1 ? "Repositories" : "Repository", f.repos.map(short).join(", "));
			case "agent":
				return v("Agent", f.agent);
			case "model":
				return v("Model", p.model);
			case "credentials":
				return f.credentials ? { field, label: "Credentials", value: f.credentials.map((id) => k.creds.find((c) => (c.id || c.name) === id)).map((c) => (c ? credLabel(c).title : "")).filter(Boolean).join(", ") || "none" } : null;
			case "network":
				return v("Can reach", f.network && reachLabel(f.network));
			case "machine":
				return v("Machine", f.machine && name(f.machine, k.machines));
			case "delegate":
				return f.delegate === undefined ? null : v("Other agents", f.delegate ? "may start them" : "may not start them");
			case "browser_profiles":
				return v("Chrome profiles", f.browser_profiles?.join(", "));
			case "workflow":
				return v("Workflow", f.from && name(f.from, k.workflows));
			case "when":
				return v("When", f.when && whenText(f.when));
			case "page":
				return v("Page", typeof answer.page === "string" ? (k.pages.find((x) => x.id === answer.page)?.name ?? null) : null);
		}
		return null;
	};
	const lines = fields.flatMap(([n]) => line(n) ?? []);
	return [...lines, ...p.dropped.map((d) => ({ field: "", label: "Not found", value: d }))];
}
