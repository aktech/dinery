// The command bar's ask while it works: each real step with what it found,
// the slow one with its running time, the fields decided so far (each one a
// place to open the form at), and on failure the exact reason and a retry.

import { useEffect, useRef, useState } from "preact/hooks";
import { decided, slowest } from "./ask-progress";
import type { Ask } from "./command-bar";
import { Button, Icon, Kbd } from "./ui";

/** Seconds, to a tenth under ten. */
const secs = (ms: number) => (ms < 10_000 ? `${(ms / 1000).toFixed(1)}s` : `${Math.round(ms / 1000)}s`);

/** The time now, every 100ms while `on`. */
function useNow(on: boolean): number {
	const [now, setNow] = useState(Date.now());
	useEffect(() => {
		if (!on) return;
		const t = setInterval(() => setNow(Date.now()), 100);
		return () => clearInterval(t);
	}, [on]);
	return on ? Math.max(now, Date.now()) : now;
}

export function AskSteps({ ask, onBack, onRetry, onFocus }: { ask: Extract<Ask, { state: "asking" | "error" }>; onBack: () => void; onRetry: () => void; onFocus: (field: string | null) => void }) {
	const asking = ask.state === "asking";
	const now = useNow(asking);
	const slow = asking ? slowest(ask.progress, now) : null;
	const lines = ask.known ? decided(ask.progress.fields ?? [], ask.known) : [];
	const focus = asking ? ask.focus : null;
	const retry = useRef<HTMLDivElement>(null);
	useEffect(() => {
		if (!asking) retry.current?.querySelector("button")?.focus();
	}, [asking]);
	return (
		<div class="pal-pane ask-steps">
			<ol class="ask-list" aria-label="Setting it up">
				{ask.progress.steps.map((s) => (
					<li key={s.key} class={`ask-step ${s.state}`}>
						<span class="ask-mark" aria-hidden="true">
							{s.state === "done" ? <Icon.check size={14} /> : s.state === "failed" ? <Icon.alert size={14} /> : <span class="ask-dot" />}
						</span>
						<span class="ask-label">
							{s.label}
							{s.detail && s.state !== "failed" && <span class="ask-detail"> ({s.detail})</span>}
						</span>
						{slow?.key === s.key && slow.ms >= 1000 ? (
							<span class="ask-time" aria-hidden="true">
								{secs(slow.ms)}
							</span>
						) : s.took !== undefined && s.took >= 500 ? (
							<span class="ask-time">{secs(s.took)}</span>
						) : null}
						<span class="visually-hidden">{s.state === "done" ? ", done" : s.state === "failed" ? ", failed" : ", in progress"}</span>
					</li>
				))}
			</ol>
			{lines.length > 0 && (
				<section class="ask-fields" aria-label="Decided so far">
					<p class="ask-fields-head">{asking ? "Decided so far. Pick one to open the form at it." : "Decided before it stopped"}</p>
					<ul>
						{lines.map((l) => (
							<li key={`${l.field}:${l.label}:${l.value}`}>
								<button type="button" class={`ask-field${l.field ? "" : " dropped"}`} aria-pressed={l.field ? focus === l.field : undefined} disabled={!asking || !l.field} onClick={() => onFocus(l.field)}>
									<span class="ask-field-k">{l.label}</span>
									<span class="ask-field-v">{l.value}</span>
									{focus === l.field && <span class="ask-field-at">opens here</span>}
								</button>
							</li>
						))}
					</ul>
				</section>
			)}
			{ask.state === "error" ? (
				<div class="ask-error" role="alert" ref={retry}>
					<p>Could not set it up: {ask.message}.</p>
					<div class="ask-actions">
						<Button class="btn-primary" onClick={onRetry} icon={Icon.refresh}>
							Try again
						</Button>
						<Button class="btn-quiet" onClick={onBack} icon={Icon.back}>
							Edit the sentence
						</Button>
					</div>
				</div>
			) : (
				<p class="ask-foot" aria-hidden="true">
					<span>
						<Kbd keys={["esc"]} />
						Cancel
					</span>
					<span>Edit the sentence to ask again</span>
				</p>
			)}
		</div>
	);
}
