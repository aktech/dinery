// A machine's picture, the same in the sidebar and in Settings.

import type { JSX } from "preact";

/** A machine's own avatar: a symmetric 5 by 5 pattern and a hue, both from its id, so it looks the same everywhere. */
export function HostAvatar({ id }: { id: string }) {
	let h = 2166136261;
	for (let i = 0; i < id.length; i++) h = Math.imul(h ^ id.charCodeAt(i), 16777619) >>> 0;
	const hue = h % 360;
	const cells: JSX.Element[] = [];
	for (let y = 0; y < 5; y++)
		for (let x = 0; x < 3; x++)
			if ((h >>> ((y * 3 + x) % 31)) & 1)
				for (const cx of x === 2 ? [2] : [x, 4 - x]) cells.push(<rect key={`${cx}-${y}`} x={cx} y={y} width="1" height="1" />);
	return (
		<svg class="host-avatar" viewBox="-1 -1 7 7" width="20" height="20" aria-hidden="true" style={{ background: `hsl(${hue} 70% 92%)`, color: `hsl(${hue} 55% 45%)` }}>
			<g fill="currentColor">{cells}</g>
		</svg>
	);
}
