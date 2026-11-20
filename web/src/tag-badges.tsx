// A credential's tags as coloured pills, each in its name's colour, the same
// on every page (styles.css .tag-pill, cred-tags.ts tagHue).

import { tagHue } from "./cred-tags";

export function TagBadges({ tags }: { tags?: string[] }) {
	return tags?.length ? (
		<span class="cred-tags">
			{tags.map((t) => (
				<span key={t} class="tag-pill" data-hue={tagHue(t)}>
					{t}
				</span>
			))}
		</span>
	) : null;
}
