// The banner every form a command bar proposal opens shows above it: what
// was typed, who filled it in, what it gives, and what was left out.

import type { ComponentChildren, ComponentType } from "preact";
import type { Asked } from "./proposal-forms";
import { Icon } from "./ui";

/** A credential list in words: "checking the credentials…" while it loads. */
export function gets(names: string[] | null): string {
	return names === null ? "checking the credentials…" : names.length ? names.join(", ") : "no credentials";
}

/** `then`: what the person does once they have checked it ("start", "save"). */
export function ProposalFacts({ asked, then, facts }: { asked: Asked; then: string; facts: { icon: ComponentType<{ size?: number }>; text: string; node?: ComponentChildren }[] }) {
	return (
		<section class="proposal-facts" aria-label="Proposed">
			<p class="proposal-from">
				<Icon.sparkles size={14} />
				<span>
					Filled in from "{asked.text}" by {asked.by}. Check it, then {then}.
				</span>
			</p>
			<ul>
				{facts.map(({ icon: I, text, node }) => (
					<li key={text}>
						<I size={14} />
						<span>{node ?? text}</span>
					</li>
				))}
				{asked.dropped.length > 0 && (
					<li class="proposal-dropped">
						<Icon.alert size={14} />
						<span>Not found, so left out: {asked.dropped.join(", ")}.</span>
					</li>
				)}
			</ul>
		</section>
	);
}
