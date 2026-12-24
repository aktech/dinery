// The app's own icons: every sidebar row, header tool, settings section and empty picture. Each draws in the icon
// set chosen now (icon-sets.tsx, switched by icon-switch.tsx), so every call site stays the same whichever set is on.

import type { JSX } from "preact";
import { useId } from "preact/hooks";
import type { SectionId } from "./settings-sections";
import { ICON_NAMES, ICON_SETS, type IconName } from "./icon-sets";
import { useIcons } from "./icon-switch";
import "./icons.css";

type P = { size?: number };

const icon = (name: IconName) => {
	const C = ({ size = 20 }: P) => {
		const set = ICON_SETS[useIcons() - 1];
		const id = `ik${useId()}`;
		return (
			<svg class={`ri ri-${name}`} width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
				{set.draw(name, id)}
			</svg>
		);
	};
	return C;
};

export const Riso = Object.fromEntries(ICON_NAMES.map((n) => [n, icon(n)])) as Record<IconName, (p: P) => JSX.Element>;

/** Each Settings section's icon, for the settings sidebar and its breadcrumb. */
export const RISO_SECTION: Record<SectionId, (p: P) => JSX.Element> = {
	"agent-defaults": Riso.agents,
	credentials: Riso.key,
	providers: Riso.cpu,
	connectors: Riso.plug,
	"browser-profiles": Riso.globe,
	sandboxes: Riso.box,
	machines: Riso.hosts,
	users: Riso.users,
	notifications: Riso.bell,
	voice: Riso.voice,
	appearance: Riso.palette,
};

/** The empty chat's picture: the agent and its chat bubble, large, in the chosen set. */
export function RisoDesk() {
	const set = ICON_SETS[useIcons() - 1];
	const id = `ik${useId()}`;
	return (
		<svg class="ri ri-desk" viewBox="0 0 220 170" width="220" height="170" aria-hidden="true">
			<g transform="translate(22 46) scale(4.9)">{set.draw("agents", `${id}a`)}</g>
			<g transform="translate(132 18) scale(3)">{set.draw("chat", `${id}c`)}</g>
		</svg>
	);
}
