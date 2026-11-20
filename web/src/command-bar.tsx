// The command bar's second half: a sentence typed into Search (Ctrl K) is
// sent to a model the machine has, and its proposal comes back as the New
// agent form filled in. The model only proposes: the form waits on Start.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { useAgentDefs } from "./agent-defs-store";
import { useMachineChoice } from "./agent-fields";
import { formOf, handOff, scheduleDraft, workflowDraft } from "./proposal-forms";
import { begin, end, fail, fromMachine, type Progress } from "./ask-progress";
import { AskSteps } from "./ask-steps";
import { catalogOf, knownFor, proposalOf, type Known, type Proposal } from "./intent";
import { goTo } from "./link";
import { NewAgent } from "./new-agent";
import { loadPresets } from "./presets";
import { cachedRepos, recentStarts } from "./repos";
import { SOURCES, type Hit, type Sources } from "./search";
import type { Replies } from "./transport";
import type { Request, Response } from "./types";
import { Button, Icon } from "./ui";
import type { View } from "./view";

export type Ask =
	| { state: "idle" }
	| { state: "asking"; text: string; progress: Progress; known: Known | null; focus: string | null }
	| { state: "error"; text: string; message: string; progress: Progress; known: Known | null }
	| { state: "ready"; text: string; by: string; proposal: Proposal; progress: Progress; focus: string | null };

const NOTHING: Sources = { rows: [], machines: [], workflows: [], schedules: [], github: [], artifacts: [] };
/** The places a proposal may open: the pages and the settings sections. */
const PLACES: Hit[] = [...SOURCES.pages(NOTHING), ...SOURCES.settings(NOTHING)];

const count = (n: number) => String(n);

/**
 * Asks the default machine what a sentence wants, showing each real step as
 * it happens; the latest ask wins, and cancel hangs up on the machine.
 */
export function useAsk(dine: Dine) {
	const [machine] = useMachineChoice(dine);
	const { data: defs } = useAgentDefs(dine);
	const [ask, setAsk] = useState<Ask>({ state: "idle" });
	const seq = useRef(0);
	const live = useRef<Replies | null>(null);
	const hangUp = () => {
		live.current?.close();
		live.current = null;
	};
	const run = async (text: string) => {
		hangUp();
		const n = ++seq.current;
		const now = () => Date.now();
		let progress: Progress = { steps: [] };
		let known: Known | null = null;
		let focus: string | null = null;
		const current = () => n === seq.current;
		const show = (p: Progress) => {
			progress = p;
			if (current()) setAsk((a) => ({ state: "asking", text, progress: p, known, focus: a.state === "asking" ? a.focus : focus }));
		};
		const failed = (message: string) => {
			const doing = progress.steps.find((x) => x.state === "doing");
			if (doing) progress = fail(progress, doing.key, now(), message);
			if (current()) setAsk({ state: "error", text, message, progress, known });
		};
		const m = dine.states.get(machine ?? "");
		if (!m) return failed("no machine is online to ask");
		const req = (r: Request): Promise<Response> => dine.request(m.machine, r);
		/** Runs one step: shown while it runs, then what it found. */
		const step = async <T,>(key: string, label: string, work: Promise<T>, found: (v: T) => string): Promise<T> => {
			show(begin(progress, key, label, now()));
			const v = await work;
			show(end(progress, key, now(), found(v)));
			return v;
		};
		const saved = cachedRepos(m.machine.id);
		try {
			const [creds, presets, repos, profiles] = await Promise.all([
				step("creds", "Reading your credentials", req({ op: "cred_list" }).then((r) => (r.result === "credentials" ? r.credentials : []), () => []), (l) => count(l.length)),
				step("agents", "Checking agents", loadPresets(m.machine.id, req), (l) => count(l.filter((p) => p.ready).length)),
				// The list New agent cached, else the machine's own (it keeps one too).
				step(
					"repos",
					"Looking up repositories",
					saved ? Promise.resolve({ repos: saved, loading: false }) : req({ op: "github_repos" }).then((r) => (r.result === "repos" ? { repos: r.repos, loading: !!r.loading } : { repos: [], loading: false }), () => ({ repos: [], loading: false })),
					// The machine is still fetching a long list: what it had so far.
					(l) => (l.loading ? `${l.repos.length} so far, the rest still loading` : count(l.repos.length)),
				).then((l) => l.repos),
				step("profiles", "Reading Chrome profiles", req({ op: "chrome_profile_list" }).then((r) => (r.result === "chrome_profiles" ? r.profiles.map((p) => p.name) : []), () => []), (l) => count(l.length)),
			]);
			if (!current()) return;
			known = knownFor(
				{
					machines: [...dine.states.values()].map((s) => ({ id: s.machine.id, name: s.machine.name })),
					repos: [...new Set([...recentStarts().map((r) => r.url), ...repos.map((r) => `https://github.com/${r.name}`)])],
					agents: presets.filter((p) => p.ready).map((p) => p.id),
					creds,
					workflows: defs.defs.map((d) => ({ id: d.id, name: d.name })),
					pages: PLACES.map((h) => ({ id: h.key, name: h.label })),
					browserProfiles: profiles,
				},
				text,
			);
			show(begin(progress, "send", `Sending to ${m.machine.name}`, now()));
			const replies = await dine.requestStream(m.machine, { op: "propose", text, catalog: catalogOf(known, text), stream: true });
			if (!current()) return replies.close();
			live.current = replies;
			for (;;) {
				const r = await replies.next();
				if (!current()) return;
				if (r === undefined) return failed(`${m.machine.name} closed the connection before answering`);
				if (r.result === "propose_step") {
					show(fromMachine(progress, r.step, now()));
					continue;
				}
				live.current = null;
				if (r.result !== "proposal") return failed(r.result === "error" ? r.message : `unexpected reply: ${r.result}`);
				// An older machine answers without steps: it was asked all the same.
				const asked = progress.steps.some((x) => x.key === "model") ? "model" : "send";
				progress = begin(end(progress, asked, now()), "open", "Opening the form", now());
				return setAsk((a) => ({ state: "ready", text, by: r.model, proposal: proposalOf(r.action, known!), progress, focus: a.state === "asking" ? a.focus : null }));
			}
		} catch (e) {
			if (current()) failed(e instanceof Error ? e.message : String(e));
		}
	};
	/** Stops asking, hangs up, and goes back to the sentence. */
	const reset = () => {
		seq.current++;
		hangUp();
		setAsk({ state: "idle" });
	};
	/** The decided field the form opens at, or none. */
	const focusOn = (field: string | null) => setAsk((a) => (a.state === "asking" ? { ...a, focus: a.focus === field ? null : field } : a));
	return { ask, run, reset, focusOn };
}

/** What the bar shows for an ask: the wait, the reason it failed, or the proposal to confirm. */
/** Where a decided field is on New agent: its input, or the section that holds it. */
const FIELD_AT: Record<string, string> = {
	prompt: "#prompt",
	repos: ".na-repos input, .na-add-repo",
	agent: ".na-agents [aria-checked=true], .na-agents button",
	credentials: '[data-section="access"] .disclosure-head',
	network: '[data-section="network"] .disclosure-head',
	machine: '[data-section="machine"] .disclosure-head',
	delegate: '[data-section="delegation"] .disclosure-head',
	workflow: "#start-from",
};

/** Brings the field the person picked while asking into view, opening its section. */
function focusField(root: HTMLElement, field: string) {
	const el = root.querySelector<HTMLElement>(FIELD_AT[field] ?? "");
	if (!el) return;
	if (el.classList.contains("disclosure-head") && el.getAttribute("aria-expanded") === "false") el.click();
	el.scrollIntoView({ block: "center" });
	el.focus();
}

export function AskPane({ dine, ask, onClose, onBack, onRetry, onFocus }: { dine: Dine; ask: Exclude<Ask, { state: "idle" }>; onClose: () => void; onBack: () => void; onRetry: () => void; onFocus: (field: string | null) => void }) {
	const pane = useRef<HTMLDivElement>(null);
	const go = (v: View) => {
		onClose();
		goTo(v);
	};
	useEffect(() => {
		if (ask.state !== "ready") return;
		pane.current?.querySelector<HTMLButtonElement>(".pal-confirm")?.focus();
		if (ask.focus && pane.current) focusField(pane.current, ask.focus);
		// A new workflow or schedule opens its own form, filled in.
		const p = ask.proposal;
		const asked = { text: ask.text, by: ask.by, dropped: p.dropped };
		const form = formOf(p);
		if (p.kind === "create_workflow" && form) {
			handOff({ form: "workflow", draft: workflowDraft(p), when: p.fill.when, asked });
			go(form);
		} else if (p.kind === "create_schedule" && form) {
			handOff({ form: "schedule", draft: scheduleDraft(p), asked });
			go(form);
		}
	}, [ask.state]);
	if (ask.state === "asking" || ask.state === "error") return <AskSteps ask={ask} onBack={onBack} onRetry={onRetry} onFocus={onFocus} />;
	const p = ask.proposal;
	if (p.kind === "start_agent" || p.kind === "start_workflow") {
		const { prompt, from, ...rest } = p.fill;
		return (
			<div class="pal-pane pal-proposal" ref={pane}>
				<NewAgent
					dine={dine}
					fill={{ prompt, from, proposed: { ...rest, text: ask.text, by: ask.by, asked: p.model, dropped: p.dropped } }}
					onStarted={(machine, agent) => go({ name: "agent", machine, agent })}
					onCancel={onClose}
				/>
			</div>
		);
	}
	if (p.kind === "create_workflow" || p.kind === "create_schedule")
		return (
			<div class="pal-pane pal-ask" aria-live="polite">
				<Icon.open size={18} />
				<p>Opening {p.kind === "create_workflow" ? "New workflow" : "New schedule"}, filled in…</p>
			</div>
		);
	const place = p.kind === "open_page" ? PLACES.find((h) => h.key === p.page) : undefined;
	const view: View | undefined = place?.to && "view" in place.to ? place.to.view : undefined;
	const label = place?.label ?? "";
	return (
		<div class="pal-pane pal-ask" ref={pane}>
			{view ? <Icon.open size={18} /> : <Icon.info size={18} />}
			<div>
				{view ? (
					<>
						<p>Open {label}.</p>
						<Button class="btn-primary pal-confirm" onClick={() => go(view)} icon={Icon.open}>
							Open {label}
						</Button>
					</>
				) : (
					<>
						<p>That is not something the command bar can set up.{p.dropped.length ? ` Not found: ${p.dropped.join(", ")}.` : ""} Try other words, or search.</p>
						<Button class="btn-quiet pal-confirm" onClick={onBack} icon={Icon.back}>
							Back to search
						</Button>
					</>
				)}
			</div>
		</div>
	);
}
