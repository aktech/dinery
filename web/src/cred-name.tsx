// One credential as a person reads it, wherever it appears: its service's
// mark, whose account it is (never its id as the name), the id dim beside it,
// and what it lets a sandbox reach.

import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { credLabel, credScope } from "./cred-identity";
import { ToggleRow } from "./settings-row";
import { TagBadges } from "./tag-badges";
import type { CredInfo, MachineInfo } from "./types";
import { CredIcon } from "./ui";

/** "GitHub · @octocat  github": the account, then the dine id in a dim mono column when it says something more. */
export function CredName({ c, badge }: { c: CredInfo; badge?: ComponentChildren }) {
	const l = credLabel(c);
	return (
		<>
			{l.title}
			{badge && <> {badge}</>}
			<CredTags c={c} />
			{!l.title.split(" · ").includes(c.name) && <span class="cred-id mono">{c.name}</span>}
		</>
	);
}

/** A credential's tags. */
export function CredTags({ c }: { c: CredInfo }) {
	return <TagBadges tags={c.tags} />;
}

/** A switch that gives a sandbox, agent or workflow one credential. */
export function CredToggle({ c, badge, ...input }: { c: CredInfo; badge?: ComponentChildren; checked: boolean; disabled?: boolean; onChange: () => void; "aria-label": string }) {
	return <ToggleRow mark={<CredIcon c={c} />} title={<CredName c={c} badge={badge} />} detail={credScope(c)} {...input} />;
}

/** The credentials a machine holds, to name the ones a list refers to; empty until it answers. */
export function useCreds(dine: Dine, machine: MachineInfo | undefined, online: boolean): CredInfo[] {
	const [creds, setCreds] = useState<CredInfo[]>([]);
	useEffect(() => {
		if (!machine || !online) return;
		dine.request(machine, { op: "cred_list" }).then(
			(r) => r.result === "credentials" && setCreds(r.credentials),
			() => {},
		);
	}, [machine?.id, online]);
	return creds;
}

/** "Gets: GitHub · @octocat [work], Claude · …": the credentials a proposal gives, each with its tags; a reference
 * no credential matches keeps its id. Null while the credentials load. */
export function GetsCreds({ creds }: { creds: (CredInfo | string)[] | null }) {
	if (creds === null) return <>Gets: checking the credentials…</>;
	if (!creds.length) return <>Gets: no credentials</>;
	return (
		<>
			Gets: <CredNames creds={creds} />
		</>
	);
}

/** "GitHub · @octocat [work], AWS acme-dev [work]": each credential by the name its person knows it by, with its tags. */
export function CredNames({ creds }: { creds: (CredInfo | string)[] }) {
	return (
		<>
			{creds.map((c, i) => (
				<span key={typeof c === "string" ? c : c.id || c.name}>
					{i > 0 && ", "}
					{typeof c === "string" ? c : credLabel(c).title}
					{typeof c !== "string" && <TagBadges tags={c.tags} />}
				</span>
			))}
		</>
	);
}

/** The credential a reference (an id or dine name) is, else the reference itself. */
export const credOf = (ref: string, creds: CredInfo[]): CredInfo | string => creds.find((x) => x.id === ref) ?? creds.find((x) => x.name === ref) ?? ref;
