// Phone calls agents asked for (`dine call`): /calls lists them, waiting ones
// first, with each machine's limits; /calls/<id> is one call, where the owner
// approves or declines it (nothing dials before), follows it live (status and
// transcript, read every 3 s) and reads what came of it.

import { useState } from "preact/hooks";
import type { Dine } from "./dine";
import { Button, Icon, toast } from "./ui";
import { Link } from "./link";
import { useMe } from "./use-me";
import { ownerZone, showTime } from "./schedules-view";
import { useCalls, type CallStore } from "./calls-store";
import { actionsFor, costText, durationText, limitsProblem, outcomeLine, STATE_WORDS, stateTone, type KeptCall } from "./calls-view";
import type { CallLimits, CallSettings, MachineInfo } from "./types";
import "./run-page.css";
import "./run-strip.css";
import "./calls.css";

const when = (ms: number) => showTime(Math.floor(ms / 1000), ownerZone(), Math.floor(Date.now() / 1000));
const say = (e: unknown) => toast(e instanceof Error ? e.message : String(e), "bad");

function StateBadge({ k }: { k: KeptCall }) {
	return <span class={`call-state tone-${stateTone(k.call.state)}`}>{STATE_WORDS[k.call.state]}</span>;
}

/** Approve and Decline, or Hang up, for whoever may answer the call. */
function CallButtons({ dine, store, k }: { dine: Dine; store: CallStore; k: KeptCall }) {
	const m = dine.states.get(k.machine)?.machine;
	const me = useMe(dine, m);
	const [busy, setBusy] = useState(false);
	const acts = actionsFor(k.call, !!me && me.role !== "viewer");
	if (!acts.length) return null;
	const run = (f: () => Promise<unknown>, done: string) => {
		setBusy(true);
		f().then(
			() => (toast(done), setBusy(false)),
			(e) => (say(e), setBusy(false)),
		);
	};
	return (
		<div class="call-actions">
			{acts.includes("approve") && (
				<Button class="btn-primary" icon={Icon.phone} busy={busy} onClick={() => run(() => store.decide(k, true), `Calling ${k.call.ask.business}`)}>
					Approve and call
				</Button>
			)}
			{acts.includes("decline") && (
				<Button class="btn-quiet" icon={Icon.close} busy={busy} onClick={() => run(() => store.decide(k, false), "Declined")}>
					Decline
				</Button>
			)}
			{acts.includes("hang_up") && (
				<Button class="btn-danger" icon={Icon.phoneOff} busy={busy} onClick={() => run(() => store.hangUp(k), "Hanging up")}>
					Hang up
				</Button>
			)}
		</div>
	);
}

/** /calls/<id>: one call. */
export function CallPage({ dine, id }: { dine: Dine; id: string }) {
	const { data, store } = useCalls(dine);
	const k = data.list.find((x) => x.call.id === id);
	if (!k)
		return (
			<main class="content settings-page">
				{data.loaded ? (
					<div class="panel empty-panel">
						<Icon.phone size={20} />
						<p class="hint">{data.error ?? "No such call, or its machine is not online."}</p>
					</div>
				) : (
					<span class="skeleton" style="height: 320px" />
				)}
			</main>
		);
	const c = k.call;
	const limits = c.limits ?? data.settings.get(k.machine)?.limits;
	const facts: [string, string][] = [
		["Number", c.ask.to],
		["On behalf of", c.ask.on_behalf_of],
		["Asked by", c.agent_title],
		["Asked", when(c.created_ms)],
		["Machine", dine.states.get(k.machine)?.machine.name ?? k.machine],
	];
	if (limits) facts.push(["Limits", `Hangs up after ${limits.max_minutes} min · recording ${limits.record ? "on, and the voice says so" : "off"}`]);
	if (c.started_ms) facts.push(["Duration", durationText(c.started_ms, c.ended_ms ?? Date.now())]);
	const cost = costText(c.cost_milli_usd);
	if (cost) facts.push(["Cost", cost]);
	if (c.decided_by) facts.push([c.state === "declined" ? "Declined by" : "Approved by", c.decided_by === "owner" ? "the owner" : c.decided_by]);
	return (
		<main class="content run-page call-page">
			<header class="run-head">
				<h1>Call to {c.ask.business}</h1>
				<StateBadge k={k} />
				<dl class="run-facts">
					{facts.map(([key, v]) => (
						<div key={key}>
							<dt>{key}</dt>
							<dd>{v}</dd>
						</div>
					))}
					{c.ask.source && (
						<div>
							<dt>Number from</dt>
							<dd>{/^https:\/\//.test(c.ask.source) ? <a href={c.ask.source} target="_blank" rel="noopener noreferrer">{c.ask.source}</a> : c.ask.source}</dd>
						</div>
					)}
				</dl>
			</header>
			{c.state === "awaiting_approval" && (
				<section class="panel call-approve" aria-labelledby="call-approve-h">
					<h2 class="panel-title" id="call-approve-h">
						<Icon.alert size={16} />
						Approve this call?
					</h2>
					<p class="call-number">{c.ask.to}</p>
					<p>
						An AI voice calls <strong>{c.ask.business}</strong> on this number, says it is an AI assistant calling on behalf of {c.ask.on_behalf_of}, and works toward this goal:
					</p>
					<blockquote class="call-goal">{c.ask.goal}</blockquote>
					<p class="hint">Check the number is the business's own. It never gives payment details: if they ask for a card or deposit, it ends the call and tells you. Unanswered, this request expires 30 minutes after it was asked.</p>
					<CallButtons dine={dine} store={store} k={k} />
				</section>
			)}
			{c.state !== "awaiting_approval" && (
				<>
					<section class="panel" aria-labelledby="call-goal-h">
						<h2 class="panel-title" id="call-goal-h">
							Goal
						</h2>
						<p class="call-goal-text">{c.ask.goal}</p>
						<CallButtons dine={dine} store={store} k={k} />
					</section>
					{(c.outcome || c.ended_reason) && (
						<section class={`panel call-outcome tone-${c.outcome?.achieved ? "ok" : "bad"}`} aria-labelledby="call-outcome-h">
							<h2 class="panel-title" id="call-outcome-h">
								{c.outcome ? (c.outcome.achieved ? "Done" : "Not done") : "Why it ended"}
							</h2>
							<p>{outcomeLine(c)}</p>
							{c.outcome && (
								<dl class="run-facts">
									{c.outcome.confirmed_time && (
										<div>
											<dt>Confirmed</dt>
											<dd>{c.outcome.confirmed_time}</dd>
										</div>
									)}
									{c.outcome.reference && (
										<div>
											<dt>Reference</dt>
											<dd>{c.outcome.reference}</dd>
										</div>
									)}
									{c.outcome.payment_requested && (
										<div>
											<dt>Payment</dt>
											<dd>They asked for payment details; none were given.</dd>
										</div>
									)}
									{c.outcome.follow_up && (
										<div>
											<dt>Next</dt>
											<dd>{c.outcome.follow_up}</dd>
										</div>
									)}
								</dl>
							)}
							{c.recording_url && /^https:\/\//.test(c.recording_url) && (
								<p>
									<a href={c.recording_url} target="_blank" rel="noopener noreferrer">
										Open the recording
									</a>
								</p>
							)}
						</section>
					)}
					<section class="panel" aria-labelledby="call-transcript-h" aria-live="polite">
						<h2 class="panel-title" id="call-transcript-h">
							Transcript
						</h2>
						{c.transcript?.length ? (
							<ol class="call-transcript">
								{c.transcript.map((t, i) => (
									<li key={i} class={`call-turn is-${t.who}`}>
										<b>{t.who === "assistant" ? "Assistant" : c.ask.business}</b>
										<span>{t.text}</span>
									</li>
								))}
							</ol>
						) : (
							<p class="hint">{c.state === "declined" || c.state === "expired" ? "The call was never placed." : "Nothing said yet. Lines appear here as Vapi reports them."}</p>
						)}
					</section>
				</>
			)}
		</main>
	);
}

function CallRow({ k }: { k: KeptCall }) {
	const c = k.call;
	return (
		<li class="run-history-row">
			<Link to={{ name: "call", id: c.id }} class="run-history-main" label={`Call to ${c.ask.business}, ${STATE_WORDS[c.state]}`}>
				<span class="run-history-icon" aria-hidden="true">
					<Icon.phone size={18} />
				</span>
				<span class="run-history-text">
					<span class="run-history-line">
						<span class="run-history-when">{c.ask.business}</span>
						<StateBadge k={k} />
					</span>
					<span class="run-history-preview">
						{c.ask.to} · {c.agent_title} · {when(c.created_ms)}
						{c.state !== "awaiting_approval" && <> · {outcomeLine(c)}</>}
					</span>
				</span>
			</Link>
		</li>
	);
}

/** One machine's limits, which the owner changes. */
function LimitsForm({ store, machine, s }: { store: CallStore; machine: MachineInfo; s: CallSettings }) {
	const [l, setL] = useState<CallLimits>(s.limits);
	const [busy, setBusy] = useState(false);
	const why = limitsProblem(l);
	const num = (key: "max_minutes" | "per_day" | "daily_spend_usd") => (e: { currentTarget: HTMLInputElement }) => setL({ ...l, [key]: Number(e.currentTarget.value) });
	const save = () => {
		setBusy(true);
		store.setLimits(machine.id, l).then(
			() => (toast(`Saved the call limits of ${machine.name}`), setBusy(false)),
			(e) => (say(e), setBusy(false)),
		);
	};
	return (
		<form
			class="call-limits"
			onSubmit={(e) => {
				e.preventDefault();
				if (!why) save();
			}}
		>
			<div class="field">
				<label for={`cl-min-${machine.id}`}>Longest call (minutes)</label>
				<input id={`cl-min-${machine.id}`} class="input" type="number" min={1} max={15} step={1} value={l.max_minutes} disabled={!s.editable} onInput={num("max_minutes")} />
			</div>
			<div class="field">
				<label for={`cl-day-${machine.id}`}>Calls per day</label>
				<input id={`cl-day-${machine.id}`} class="input" type="number" min={1} max={50} step={1} value={l.per_day} disabled={!s.editable} onInput={num("per_day")} />
			</div>
			<div class="field">
				<label for={`cl-usd-${machine.id}`}>Daily spend limit (US$)</label>
				<input id={`cl-usd-${machine.id}`} class="input" type="number" min={1} max={100} step={1} value={l.daily_spend_usd} disabled={!s.editable} onInput={num("daily_spend_usd")} />
			</div>
			<label class="call-record">
				<input type="checkbox" checked={l.record} disabled={!s.editable} onChange={(e) => setL({ ...l, record: e.currentTarget.checked })} />
				<span>Record calls. The voice tells the other side at the start; off, nothing is recorded.</span>
			</label>
			{s.editable && (
				<Button type="submit" class="btn-quiet" icon={Icon.save} busy={busy} why={why ?? undefined}>
					Save limits
				</Button>
			)}
		</form>
	);
}

/** /calls: every call the person may see, and each machine's set-up and limits. */
export function CallsPage({ dine }: { dine: Dine }) {
	const { data, store } = useCalls(dine);
	const machines = [...dine.states.values()].filter((m) => m.link === "online").map((m) => m.machine);
	const connected = machines.filter((m) => data.settings.get(m.id)?.connected);
	return (
		<main class="content settings-page">
			<div class="page-head">
				<h1 class="head-with-icon">
					<Icon.phone size={24} />
					Calls
				</h1>
				<p class="sub">
					Phone calls your agents asked for with <code>dine call</code>. An AI voice places each one only after you approve it here, says it is an AI assistant calling on your behalf, and never gives payment details.
				</p>
			</div>
			{data.error && <p class="tone-bad">{data.error}</p>}
			{data.loaded && !connected.length && (
				<p class="hint">
					No machine can place calls yet. Connect Vapi in <Link to={{ name: "config", section: "connectors" }}>Settings &gt; Connectors</Link>, under Phone calls.
				</p>
			)}
			{data.loaded ? (
				data.list.length ? (
					<div class="run-history">
						<ol>
							{data.list.map((k) => (
								<CallRow key={`${k.machine}:${k.call.id}`} k={k} />
							))}
						</ol>
					</div>
				) : (
					<p class="hint nothing-yet">No calls yet. Ask an agent to book a table or ring a business for you.</p>
				)
			) : (
				<span class="skeleton" style="height: 240px" />
			)}
			{connected.map((m) => (
				<section key={m.id} class="panel" aria-labelledby={`limits-${m.id}`}>
					<h2 class="panel-title" id={`limits-${m.id}`}>
						Limits on {m.name}
					</h2>
					<LimitsForm store={store} machine={m} s={data.settings.get(m.id)!} />
				</section>
			))}
		</main>
	);
}
