// Each design direction's own pictures (look.tsx): what an empty page, the empty chat or the sign-in shows beside its
// words. Live chips (2): real dine moments as small floating cards, built from the app's own parts.

import { useEffect, useState } from "preact/hooks";
import { useLook } from "./look";
import { Glyph, Icon, KindTile, OsMark } from "./ui";

const UBUNTU = { id: "ubuntu", like: ["debian"], name: "Ubuntu 24.04.1 LTS", version: "24.04", arch: "x86_64" };

/** The agent's minutes tick once, a while after the chips arrive: a change, never a loop. */
function useTickOnce(from: number, after: number) {
	const [n, set] = useState(from);
	useEffect(() => {
		const t = setTimeout(() => set(from + 1), after);
		return () => clearTimeout(t);
	}, []);
	return n;
}

/** Four moments from a day with dine, as the app draws them: an agent at work, a call let out, a secret swapped on
 * the way out, a machine and its sandboxes. */
export function LiveChips({ machine = "workstation", where }: { machine?: string; where: string }) {
	const mins = useTickOnce(2, 5200);
	return (
		<div class={`live-chips live-${where}`} aria-hidden="true">
			<div class="live-chip lc-agent">
				<KindTile brand="claude" />
				<span class="lc-main">
					<span class="lc-title">Fix the flaky checkout test</span>
					<span class="lc-sub">claude on {machine}</span>
				</span>
				<span class="lc-state working">
					<Glyph tone="working" />
					Working
				</span>
				<span class="lc-time">
					<b key={mins} class={mins > 2 ? "m-num" : undefined}>
						{mins}m
					</b>
				</span>
			</div>
			<div class="live-chip lc-net">
				<span class="lc-icon">{Icon.globe({ size: 18 })}</span>
				<span class="lc-main">
					<span class="lc-title">api.github.com</span>
					<span class="lc-sub">GET /repos/acme/web/pulls</span>
				</span>
				<span class="lc-state allowed">
					{Icon.check({ size: 15 })}
					Allowed
				</span>
			</div>
			<div class="live-chip lc-secret">
				<span class="lc-icon">{Icon.key({ size: 18 })}</span>
				<span class="lc-main">
					<span class="lc-title">
						<code>GITHUB_TOKEN</code>
					</span>
					<span class="lc-sub">Swapped in on the way out</span>
				</span>
			</div>
			<div class="live-chip lc-machine">
				<span class="lc-icon lc-os">
					<OsMark os={UBUNTU} size={18} />
				</span>
				<span class="lc-main">
					<span class="lc-title">{machine}</span>
					<span class="lc-sub">3 sandboxes</span>
				</span>
				<span class="lc-online">Online</span>
			</div>
		</div>
	);
}

/** What a direction shows beside an empty page's words or the sign-in's steps. */
export function LookArt({ where, machine }: { where: "empty" | "signin"; machine?: string }) {
	const look = useLook();
	if (look === 2) return <LiveChips where={where} machine={machine} />;
	return null;
}

/** The empty chat's picture. */
export function LookDesk() {
	const look = useLook();
	if (look === 2) return <LiveChips where="chat" />;
	return null;
}
