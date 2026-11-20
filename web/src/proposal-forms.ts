// What each command bar proposal opens, and what that form starts filled
// with. A field the sentence did not fill keeps the form's own default.

import { blankDef } from "./agent-defs.ts";
import { describe } from "./recurrence.ts";
import type { Proposal, ProposedWhen } from "./intent";
import type { AgentDef, Network } from "./types";
import type { View } from "./view";

/** The form a proposal opens: New agent, the workflow editor or New schedule. */
export function formOf(p: Proposal): View | undefined {
	switch (p.kind) {
		case "start_agent":
		case "start_workflow":
			return { name: "new" };
		case "create_workflow":
			return { name: "workflow-new" };
		case "create_schedule":
			return p.fill.from ? { name: "schedule-new", def: p.fill.from } : { name: "schedule-new" };
		default:
			return undefined;
	}
}

/** A new workflow from a proposal: every setting the sentence gave. */
export function workflowDraft(p: Proposal): AgentDef {
	const f = p.fill;
	const d = blankDef();
	return {
		...d,
		name: f.name ?? "",
		prompt: f.prompt ?? "",
		repos: f.repos,
		credentials: f.credentials ?? d.credentials,
		network: f.network ?? d.network,
		...(f.agent ? { harness: { kind: "preset", id: f.agent } as const } : {}),
		model: p.model ?? null,
		machine: f.machine ?? null,
		delegate: f.delegate === 1,
		browser_profiles: f.browser_profiles ?? [],
	};
}

/** What New schedule starts with. Unset: the form's own default. */
export interface ScheduleDraft {
	name?: string;
	prompt?: string;
	repos: string[];
	agent?: string;
	/** A machine id. */
	machine?: string;
	credentials?: string[];
	network?: Network;
	delegate?: number;
	/** Some of the person's Chrome profiles, by name. */
	browser_profiles?: string[];
	/** A workflow each run starts. */
	def?: string;
	when?: ProposedWhen;
}

export function scheduleDraft(p: Proposal): ScheduleDraft {
	const f = p.fill;
	const out: ScheduleDraft = { name: f.name, prompt: f.prompt, repos: f.repos, agent: f.agent, machine: f.machine, credentials: f.credentials, network: f.network, delegate: f.delegate, browser_profiles: f.browser_profiles, def: f.from, when: f.when };
	for (const k of Object.keys(out) as (keyof ScheduleDraft)[]) if (out[k] === undefined) delete out[k];
	return out;
}

/** When a proposal says it runs, in words: "Every day at 9:00". */
export function whenText(w: ProposedWhen): string {
	return w.kind === "cron" ? describe(w.expr) : `Once, ${w.local.replace("T", " at ")}`;
}

/** The sentence a form was filled in from, for its banner. */
export interface Asked {
	text: string;
	/** The model that proposed it. */
	by: string;
	/** What the model named that does not exist, as "credential x". */
	dropped: string[];
}

/** A proposal on its way to the form it opens. */
export type HandOff =
	| { form: "workflow"; draft: AgentDef; when?: ProposedWhen; asked: Asked }
	| { form: "schedule"; draft: ScheduleDraft; asked: Asked };

let pending: HandOff | null = null;

/** Keeps `h` for the next `form` that opens. */
export function handOff(h: HandOff): void {
	pending = h;
}

/** The proposal waiting for `form`, once: a later visit opens it empty. */
export function takeHandOff<F extends HandOff["form"]>(form: F): Extract<HandOff, { form: F }> | null {
	const h = pending;
	if (h?.form !== form) return null;
	pending = null;
	return h as Extract<HandOff, { form: F }>;
}
