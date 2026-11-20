// The credentials an agent starts with, on its boot screen: a list by
// provider, each row the service's logo, whose it is, and its tags.

import { accessGroups } from "./boot-access-view";
import { TagBadges } from "./tag-badges";
import type { CredInfo } from "./types";
import { CredIcon } from "./ui";

export function BootAccess({ granted }: { granted: (CredInfo | string)[] }) {
	if (!granted.length) return <p class="boot-access boot-access-none">No credentials</p>;
	return (
		<section class="boot-access" aria-label="Credentials it gets">
			{accessGroups(granted).map((g) => (
				<ul key={g.key} class="boot-cred-list" aria-label={g.label}>
					<li class="boot-cred-group" aria-hidden="true">
						{g.label}
					</li>
					{g.rows.map((r) => (
						<li key={r.key} class="boot-cred">
							<CredIcon c={r.cred ?? { name: r.name, env: "", hosts: [] }} size={14} />
							<span class="boot-cred-name">{r.name}</span>
							<TagBadges tags={r.tags} />
						</li>
					))}
				</ul>
			))}
		</section>
	);
}
