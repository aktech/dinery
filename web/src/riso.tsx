// The risograph icon set: an ink line bitten by a fixed (seeded) roughness filter over a grainy,
// misregistered ember fill, with hatching for shade. Every icon draws on a 32 unit grid and shares
// the filters and patterns in <RisoDefs>, which the app renders once. Colours come from riso.css
// (.ri-f fill, currentColor ink), so a theme only changes tokens.

import type { ComponentChildren, JSX } from "preact";
import type { SectionId } from "./settings-sections";

type P = { size?: number };

/** The shared filters and hatch patterns, rendered once at the app's root. */
export function RisoDefs() {
	return (
		<svg class="ri-defs" width="0" height="0" aria-hidden="true" focusable="false">
			<defs>
				<filter id="ri-ink" x="-20%" y="-20%" width="140%" height="140%">
					<feTurbulence type="fractalNoise" baseFrequency=".9" numOctaves={2} seed={4} result="n" />
					<feDisplacementMap in="SourceGraphic" in2="n" scale={1.3} xChannelSelector="R" yChannelSelector="G" />
				</filter>
				<filter id="ri-riso" x="-20%" y="-20%" width="140%" height="140%">
					<feTurbulence type="fractalNoise" baseFrequency="1.5" numOctaves={2} seed={9} result="n" />
					<feColorMatrix in="n" type="matrix" values="0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 -1.8 1.45" result="m" />
					<feComposite in="SourceGraphic" in2="m" operator="in" result="g" />
					<feTurbulence type="fractalNoise" baseFrequency=".4" seed={2} result="w" />
					<feDisplacementMap in="g" in2="w" scale={1.6} xChannelSelector="R" yChannelSelector="G" />
				</filter>
				<pattern id="ri-hatch" width="3" height="3" patternUnits="userSpaceOnUse" patternTransform="rotate(38)">
					<line class="ri-hl" x1="0" y1="0" x2="0" y2="3" stroke-width=".7" />
				</pattern>
				<pattern id="ri-hatch-e" width="3.2" height="3.2" patternUnits="userSpaceOnUse" patternTransform="rotate(-30)">
					<line class="ri-hl-e" x1="0" y1="0" x2="0" y2="3.2" stroke-width="1.1" />
				</pattern>
			</defs>
		</svg>
	);
}

const svg = (body: JSX.Element, name: string) => {
	const C = ({ size = 20 }: P) => (
		<svg class={`ri ri-${name}`} width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
			{body}
		</svg>
	);
	return C;
};

/** The ember print: grainy and a little off register. */
const F = ({ o, t, children }: { o?: number; t?: string; children: ComponentChildren }) => (
	<g class="ri-f" filter="url(#ri-riso)" opacity={o} transform={t}>
		{children}
	</g>
);

/** The ink line. */
const L = ({ w = 1.5, children }: { w?: number; children: ComponentChildren }) => (
	<g class="ri-l" filter="url(#ri-ink)" fill="none" stroke="currentColor" stroke-width={w} stroke-linecap="round" stroke-linejoin="round">
		{children}
	</g>
);

const H = "url(#ri-hatch)";

const BUBBLE = "M6 7.5c0-1.6 1.2-2.6 2.8-2.6h14.6c1.6 0 2.7 1.1 2.7 2.7v9.6c0 1.6-1.2 2.7-2.8 2.7H14l-5.4 4.6.6-4.6H8.8C7.2 19.9 6 18.8 6 17.2z";
const PAGE = "M8 4.6h10.6l5.8 5.8v16c0 1-.8 1.8-1.8 1.8H8c-1 0-1.8-.8-1.8-1.8V6.4c0-1 .8-1.8 1.8-1.8z";
const GH =
	"M12 .3a12 12 0 0 0-3.8 23.4c.6.1.8-.3.8-.6v-2c-3.3.7-4-1.6-4-1.6-.6-1.4-1.4-1.8-1.4-1.8-1-.7.1-.7.1-.7 1.2 0 1.9 1.2 1.9 1.2 1 1.8 2.8 1.3 3.5 1 0-.8.4-1.3.7-1.6-2.7-.3-5.5-1.3-5.5-6 0-1.2.5-2.3 1.3-3.1-.2-.4-.6-1.6 0-3.2 0 0 1-.3 3.4 1.2a11.5 11.5 0 0 1 6 0c2.3-1.5 3.3-1.2 3.3-1.2.6 1.6.2 2.8 0 3.2.9.8 1.3 1.9 1.3 3.2 0 4.6-2.8 5.6-5.5 5.9.5.4.9 1 .9 2.2v3.3c0 .3.1.7.8.6A12 12 0 0 0 12 .3";
const BELL = "M9.2 21.4v-6.8c0-4.2 3-7.4 6.8-7.4s6.8 3.2 6.8 7.4v6.8l2.4 2.6H6.8z";
const FOLDER = "M4.6 9.2c0-1.2.9-2 2-2h5.8l2.6 3h10.4c1.1 0 2 .9 2 2v11.6c0 1.1-.9 2-2 2H6.6c-1.1 0-2-.9-2-2z";
const PALETTE = "M16 5c6.4 0 11 4.4 11 9.6 0 3.4-2.6 5.2-5.4 5.2h-2.4c-1.4 0-2.2 1.2-1.6 2.4.8 1.6-.2 3.8-2.4 3.8C9.4 26 5 21.4 5 15.6 5 9.6 9.8 5 16 5z";
const MOON = "M14.7 6.1A10 10 0 1 0 25.9 17.3A8 8 0 0 1 14.7 6.1z";

/** A gear's outline: eight squared teeth around a rim, drawn once. */
const GEAR = (() => {
	const pt = (r: number, a: number) => `${(16 + r * Math.cos(a)).toFixed(2)} ${(16 + r * Math.sin(a)).toFixed(2)}`;
	const n = 8, ro = 11.2, ri = 8.4, step = (2 * Math.PI) / n, half = step * 0.22;
	let d = "";
	for (let i = 0; i < n; i++) {
		const a = i * step - Math.PI / 2;
		d += `${i ? "L" : "M"}${pt(ri, a - step / 2 + half * 0.4)}L${pt(ri, a - half)}L${pt(ro, a - half * 0.7)}L${pt(ro, a + half * 0.7)}L${pt(ri, a + half)}`;
	}
	return `${d}z`;
})();

/** Sun rays, eight short strokes. */
const RAYS = Array.from({ length: 8 }, (_, i) => {
	const a = (i * Math.PI) / 4;
	const p = (r: number) => `${(16 + r * Math.cos(a)).toFixed(2)} ${(16 + r * Math.sin(a)).toFixed(2)}`;
	return `M${p(8.6)}L${p(11.6)}`;
}).join("");

export const Riso = {
	chat: svg(
		<>
			<F t="translate(1.6 1.4)">
				<path d={BUBBLE} />
			</F>
			<L>
				<path d={BUBBLE} />
				<path d="M10.5 10.6h10.8M10.5 14.3h7.2" stroke-width="1.3" />
			</L>
		</>,
		"chat",
	),
	agents: svg(
		<>
			<F o={0.75}>
				<rect x="8.4" y="11.4" width="17" height="13" rx="3.4" />
			</F>
			<L>
				<rect x="7" y="10" width="17.5" height="13.5" rx="3.6" />
				<path d="M15.8 10V6.6" />
				<circle cx="15.8" cy="5.4" r="1.3" />
				<path d="M4.8 15v4M26.7 15v4" />
			</L>
			<circle cx="12.4" cy="16.2" r="1.5" fill="currentColor" />
			<circle cx="19.2" cy="16.2" r="1.5" fill="currentColor" />
			<path d="M12.8 20.2q3 1.6 6 0" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" filter="url(#ri-ink)" />
		</>,
		"agents",
	),
	workflows: svg(
		<>
			<F o={0.75}>
				<circle cx="8.6" cy="9.4" r="3.6" />
				<rect x="20.2" y="20.4" width="7" height="7" rx="1.8" />
			</F>
			<L>
				<circle cx="7.6" cy="8.4" r="3.6" />
				<rect x="19.2" y="19.4" width="7" height="7" rx="1.8" />
				<path d="M11.2 8.4h4.6c3.2 0 3.6 1.7 3.6 4.4v0c0 2.6-1.6 3.4-4 3.4h-3.4c-2.4 0-3.8 1-3.8 3.4 0 2.2 1.4 3.3 3.8 3.3h7.2" stroke-dasharray="0.1 2.6" stroke-width="1.7" />
			</L>
		</>,
		"workflows",
	),
	artifacts: svg(
		<>
			<F o={0.7} t="translate(1.6 1.4)">
				<path d={PAGE} />
			</F>
			<path d="M18.6 4.6v5.8h5.8z" fill={H} />
			<L>
				<path d={PAGE} />
				<path d="M18.6 4.6v5.8h5.8" />
				<path d="M10.2 15.4h10M10.2 19h10M10.2 22.6h6.2" stroke-width="1.2" />
			</L>
		</>,
		"artifacts",
	),
	transcripts: svg(
		<>
			<F o={0.7}>
				<rect x="10.6" y="6.4" width="14" height="19" rx="1" />
			</F>
			<L>
				<path d="M9.4 24V7.6c0-1.6 1.2-2.8 2.8-2.8h12.4c1.6 0 2.8 1.2 2.8 2.8s-1.2 2.8-2.8 2.8" />
				<path d="M9.4 24c0 1.7-1.3 3-3 3s-2.8-1.3-2.8-3 1.2-2.6 2.8-2.6h15.4v2.8c0 1.6-1.3 2.8-2.9 2.8H6.4" />
				<path d="M13 11.6h7.8M13 15.2h7.8M13 18.6h4.8" stroke-width="1.2" />
			</L>
		</>,
		"transcripts",
	),
	schedules: svg(
		<>
			<F o={0.55}>
				<rect x="6.2" y="8.4" width="19" height="17.4" rx="2.6" />
			</F>
			<rect x="5" y="7.2" width="19.6" height="5" fill={H} />
			<L>
				<path d="M14 25H7.6C6.2 25 5 23.8 5 22.4V9.8c0-1.4 1.2-2.6 2.6-2.6h14.4c1.4 0 2.6 1.2 2.6 2.6v4" />
				<path d="M5 12.2h19.6M10 4.6v4.6M19.6 4.6v4.6" />
				<circle class="ri-paper" cx="22.4" cy="22.6" r="5.4" />
				<path d="M22.4 19.8v3l1.9 1.4" />
			</L>
		</>,
		"schedules",
	),
	hosts: svg(
		<>
			<F o={0.7}>
				<rect x="6.6" y="7" width="20" height="19.4" rx="2.4" />
			</F>
			<path d="M5.4 5.8h4v19.4h-4z" fill={H} opacity=".8" />
			<L>
				<rect x="5.4" y="5.8" width="20" height="19.4" rx="2.4" />
				<path d="M5.4 15.5h20" />
				<path d="M14 10.6h7.4M14 20.4h7.4" stroke-width="1.2" />
			</L>
			<circle class="ri-teal" cx="9.6" cy="10.6" r="1.2" />
			<circle class="ri-teal" cx="9.6" cy="20.4" r="1.2" />
		</>,
		"hosts",
	),
	network: svg(
		<>
			<F o={0.7}>
				<rect x="13" y="4.6" width="7.6" height="6.4" rx="1.4" />
				<rect x="5" y="20.6" width="7.6" height="6.4" rx="1.4" />
				<rect x="21" y="20.6" width="7.6" height="6.4" rx="1.4" />
			</F>
			<L>
				<rect x="12" y="3.6" width="7.6" height="6.4" rx="1.4" />
				<rect x="4" y="19.6" width="7.6" height="6.4" rx="1.4" />
				<rect x="20" y="19.6" width="7.6" height="6.4" rx="1.4" />
				<path d="M15.8 10v4.6M7.8 19.6v-2.4c0-1.4 1-2.4 2.4-2.4h11.2c1.4 0 2.4 1 2.4 2.4v2.4" />
			</L>
		</>,
		"network",
	),
	github: svg(
		<g transform="translate(4 4)">
			<F o={0.6} t="translate(1.4 1.2)">
				<path d={GH} />
			</F>
			<path fill="currentColor" d={GH} />
		</g>,
		"github",
	),
	settings: svg(
		<>
			<F o={0.75}>
				<circle cx="17.4" cy="17.4" r="8.6" />
			</F>
			<L>
				<path d={GEAR} />
				<circle cx="16" cy="16" r="3.4" />
			</L>
		</>,
		"settings",
	),
	search: svg(
		<>
			<F o={0.7}>
				<circle cx="14.8" cy="14.8" r="7.4" />
			</F>
			<L>
				<circle cx="13.6" cy="13.6" r="7.6" />
				<path d="M9.4 12.2a4.4 4.4 0 0 1 3.2-3.2" stroke-width="1.2" />
				<path d="M19.4 19.4l7 7" stroke-width="2.6" />
			</L>
		</>,
		"search",
	),
	bell: svg(
		<>
			<F o={0.75} t="translate(1.4 1.2)">
				<path d={BELL} />
			</F>
			<path d="M9.2 21.4v-6.8c0-4.2 3-7.4 6.8-7.4v14.2z" fill={H} opacity=".55" />
			<L>
				<path d={BELL} />
				<path d="M16 7.2V5" />
				<path d="M13.4 26.4c.6 1.3 1.5 2 2.6 2s2-.7 2.6-2" />
			</L>
		</>,
		"bell",
	),
	plus: svg(
		<>
			<F o={0.9}>
				<circle cx="17.2" cy="17.2" r="9" />
			</F>
			<L w={2.2}>
				<path d="M16 8.6v14.8M8.6 16h14.8" />
			</L>
		</>,
		"plus",
	),
	folder: svg(
		<>
			<F o={0.7} t="translate(1.4 1.4)">
				<path d={FOLDER} />
			</F>
			<path d="M4.6 9.2c0-1.2.9-2 2-2h5.8l2.6 3v3.4H4.6z" fill={H} opacity=".7" />
			<L>
				<path d={FOLDER} />
				<path d="M4.6 13.6h22.8" />
			</L>
		</>,
		"folder",
	),
	moon: svg(
		<>
			<F o={0.75} t="translate(1.4 1.2)">
				<path d={MOON} />
			</F>
			<L>
				<path d={MOON} />
			</L>
			<path d="M24 5.4v3M22.5 6.9h3" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" filter="url(#ri-ink)" />
		</>,
		"moon",
	),
	sun: svg(
		<>
			<F o={0.85}>
				<circle cx="17" cy="17" r="5.6" />
			</F>
			<L>
				<circle cx="16" cy="16" r="5.4" />
				<path d={RAYS} />
			</L>
		</>,
		"sun",
	),
	contrast: svg(
		<>
			<F o={0.8}>
				<path d="M17.2 6.6a10 10 0 0 1 0 20z" />
			</F>
			<path d="M16 6a10 10 0 0 0 0 20z" fill={H} />
			<L>
				<circle cx="16" cy="16" r="10" />
				<path d="M16 6v20" />
			</L>
		</>,
		"contrast",
	),
	key: svg(
		<>
			<F o={0.75} t="translate(1.2 1.2)">
				<circle cx="10.4" cy="12.4" r="5.8" />
			</F>
			<L>
				<circle cx="10.4" cy="12.4" r="5.8" />
				<circle cx="9.2" cy="11.2" r="1.6" />
				<path d="M14.5 16.5l12 12" stroke-width="1.8" />
				<path d="M20.6 22.6l2.6-2.6M23.6 25.6l2.2-2.2" />
			</L>
		</>,
		"key",
	),
	cpu: svg(
		<>
			<F o={0.7}>
				<rect x="9.4" y="9.4" width="15.6" height="15.6" rx="2.4" />
			</F>
			<rect x="12.4" y="12.4" width="7.2" height="7.2" fill={H} />
			<L>
				<rect x="8" y="8" width="16" height="16" rx="2.6" />
				<rect x="12.4" y="12.4" width="7.2" height="7.2" rx="1" stroke-width="1.2" />
				<path d="M12.4 8V4.6M16 8V4.6M19.6 8V4.6M12.4 24v3.4M16 24v3.4M19.6 24v3.4M8 12.4H4.6M8 16H4.6M8 19.6H4.6M24 12.4h3.4M24 16h3.4M24 19.6h3.4" stroke-width="1.3" />
			</L>
		</>,
		"cpu",
	),
	plug: svg(
		<>
			<F o={0.75} t="translate(1.4 1.2)">
				<path d="M9 10h14v4.4c0 3.9-3.1 7-7 7s-7-3.1-7-7z" />
			</F>
			<path d="M9 10h7v11.4c-3.9 0-7-3.1-7-7z" fill={H} opacity=".6" />
			<L>
				<path d="M12.8 4.6v5.4M19.2 4.6v5.4" />
				<path d="M9 10h14v4.4c0 3.9-3.1 7-7 7s-7-3.1-7-7z" />
				<path d="M16 21.4v2.6c0 2-1.4 3.4-3.4 3.4h-2" />
			</L>
		</>,
		"plug",
	),
	globe: svg(
		<>
			<F o={0.6}>
				<circle cx="17.2" cy="17.2" r="10" />
			</F>
			<L>
				<circle cx="16" cy="16" r="10.4" />
				<path d="M16 5.6c-3.6 3-5 6.6-5 10.4s1.4 7.4 5 10.4M16 5.6c3.6 3 5 6.6 5 10.4s-1.4 7.4-5 10.4" stroke-width="1.3" />
				<path d="M6.4 12.4h19.2M6.4 19.6h19.2" stroke-width="1.3" />
			</L>
		</>,
		"globe",
	),
	box: svg(
		<>
			<F o={0.8} t="translate(1 1)">
				<path d="M6 9.8l10 5v12.4l-10-5z" />
			</F>
			<path d="M16 4.8l10 5-10 5-10-5z" fill={H} opacity=".7" />
			<L>
				<path d="M16 4.8l10 5v12.4l-10 5-10-5V9.8z" />
				<path d="M6 9.8l10 5 10-5M16 14.8v12.4" />
			</L>
		</>,
		"box",
	),
	users: svg(
		<>
			<F o={0.75} t="translate(1.2 1)">
				<circle cx="12.4" cy="11" r="4" />
				<path d="M4.6 25.6c.6-4.6 3.8-7.2 7.8-7.2s7.2 2.6 7.8 7.2z" />
			</F>
			<L>
				<circle cx="12.4" cy="11" r="4" />
				<path d="M4.6 25.6c.6-4.6 3.8-7.2 7.8-7.2s7.2 2.6 7.8 7.2z" />
				<path d="M19.4 7.4a3.7 3.7 0 1 1 1.2 7.2" />
				<path d="M22.6 18.2c2.8.6 4.6 3 5 6.6" />
			</L>
		</>,
		"users",
	),
	voice: svg(
		<>
			<F o={0.55}>
				<circle cx="17" cy="17" r="10" />
			</F>
			<L w={2}>
				<path d="M5.6 13.6v4.8M10 10v12M14.4 5.8v20.4M18.8 9.4v13.2M23.2 12.4v7.2M27.4 14.6v2.8" />
			</L>
		</>,
		"voice",
	),
	palette: svg(
		<>
			<F o={0.7} t="translate(1.2 1.2)">
				<path d={PALETTE} />
			</F>
			<L>
				<path d={PALETTE} />
			</L>
			<circle cx="10.4" cy="15.2" r="1.7" fill="currentColor" />
			<circle cx="12.8" cy="10.2" r="1.7" class="ri-teal" />
			<circle cx="18" cy="9" r="1.7" fill="currentColor" />
			<circle cx="22.2" cy="12" r="1.7" class="ri-teal" />
		</>,
		"palette",
	),
};

/** Each Settings section's icon in the risograph set, for the settings sidebar and its breadcrumb. */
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

/** The empty chat's picture: a terminal on a desk, the three cards of the mark stacked behind it. */
export function RisoDesk() {
	return (
		<svg class="ri ri-desk" viewBox="0 0 220 170" width="220" height="170" aria-hidden="true">
			<ellipse cx="110" cy="150" rx="92" ry="12" fill={H} opacity=".5" />
			<g class="ri-f" filter="url(#ri-riso)">
				<rect x="132" y="50" width="34" height="80" rx="6" opacity=".35" />
				<rect x="122" y="60" width="34" height="80" rx="6" opacity=".6" />
				<rect x="112" y="70" width="34" height="80" rx="6" />
			</g>
			<g class="ri-l" filter="url(#ri-ink)" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
				<rect class="ri-paper" x="30" y="52" width="84" height="70" rx="10" />
				<rect x="40" y="62" width="64" height="44" rx="5" />
				<path d="M52 76l10 8-10 8" stroke-width="3" />
				<path d="M68 92h18" stroke-width="3" />
				<path d="M58 122l-6 18h40l-6-18" />
				<path d="M44 140h56" />
			</g>
			<rect x="31" y="53" width="10" height="68" fill={H} opacity=".7" />
			<path d="M40 62h64v44H40z" fill="url(#ri-hatch-e)" opacity=".18" />
		</svg>
	);
}
