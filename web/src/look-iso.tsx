// Direction 2's picture (look-art.tsx): dine's machine room drawn in flat isometric geometry from the real fleet. Each
// machine is a box holding its sandboxes as cells; a working agent's cell is lit ember, one waiting on you teal, an
// idle one a dark pad, a stopped one an outline. Every machine's calls run along the floor to one gate, where the
// placeholder key is swapped for the real one, and leave lit in ember.

import { useEffect, useState } from "preact/hooks";
import type { Bay } from "./look-bays";

const C = Math.cos(Math.PI / 6);
type V = [number, number];
type P3 = (x: number, y: number, z: number) => V;

const iso =
	(s: number, ox: number, oy: number): P3 =>
	(x, y, z) => [ox + (x - y) * C * s, oy + (x + y) * 0.5 * s - z * s];
const pts = (vs: V[]) => vs.map(([a, b]) => `${a.toFixed(1)},${b.toFixed(1)}`).join(" ");

/** A box's three faces a viewer sees: the top, the face toward +x (right) and the face toward +y (left). */
function Prism({ P, x, y, z, w, d, h, cls }: { P: P3; x: number; y: number; z: number; w: number; d: number; h: number; cls: string }) {
	return (
		<g class={cls}>
			<polygon class="f-l" points={pts([P(x, y + d, z), P(x + w, y + d, z), P(x + w, y + d, z + h), P(x, y + d, z + h)])} />
			<polygon class="f-r" points={pts([P(x + w, y, z), P(x + w, y + d, z), P(x + w, y + d, z + h), P(x + w, y, z + h)])} />
			<polygon class="f-t" points={pts([P(x, y, z + h), P(x + w, y, z + h), P(x + w, y + d, z + h), P(x, y + d, z + h)])} />
		</g>
	);
}

const H = 0.7;
const CELL = 0.7;

function grid(n: number) {
	const cols = Math.max(1, Math.ceil(Math.sqrt(n)));
	return { cols, rows: Math.max(1, Math.ceil(n / cols)) };
}

/** A machine's footprint in grid units. */
function footprint(n: number) {
	// An empty machine shows four free slots.
	const g = grid(n || 4);
	return { ...g, w: g.cols + 0.5, d: g.rows + 0.5 };
}

/** Narrow windows lay the machines out in rows. */
function useNarrow() {
	const q = typeof matchMedia === "function" ? matchMedia("(max-width: 760px)") : null;
	const [n, set] = useState(q?.matches ?? false);
	useEffect(() => {
		if (!q) return;
		const on = () => set(q.matches);
		q.addEventListener("change", on);
		return () => q.removeEventListener("change", on);
	}, []);
	return n;
}

function Machine({ P, bay, lit, open }: { P: P3; bay: Bay; lit: Set<string>; open?: boolean }) {
	const f = footprint(bay.cells.length);
	const cells = bay.cells.map((c, i) => {
		const x = 0.25 + (i % f.cols) + (1 - CELL) / 2;
		const y = 0.25 + Math.floor(i / f.cols) + (1 - CELL) / 2;
		const tall = c.b === "working" || c.b === "needs";
		return <Prism key={c.key} P={P} x={x} y={y} z={H} w={CELL} d={CELL} h={tall ? 0.55 : 0.12} cls={`iso-cell c-${c.b}${lit.has(c.key) ? " lit-now" : ""}`} />;
	});
	return (
		<g class="iso-machine">
			<Prism P={P} x={0} y={0} z={0} w={f.w} d={f.d} h={H} cls="iso-box" />
			{cells}
			{bay.cells.length === 0 &&
				[0, 1, 2, 3].map((i) => {
					const x = 0.25 + (i % 2) + (1 - CELL) / 2;
					const y = 0.25 + Math.floor(i / 2) + (1 - CELL) / 2;
					return (
						<g key={i} class={`iso-slot${open && i === 3 ? " open" : ""}`}>
							<polygon points={pts([P(x, y, H), P(x + CELL, y, H), P(x + CELL, y + CELL, H), P(x, y + CELL, H)])} />
						</g>
					);
				})}
		</g>
	);
}

/** The key at the gate: drawn flat, facing the viewer. */
function Key({ x, y }: { x: number; y: number }) {
	return (
		<g class="iso-key" transform={`translate(${x} ${y})`}>
			<circle cx="0" cy="0" r="7" />
			<circle class="iso-key-hole" cx="0" cy="0" r="2.5" />
			<rect x="6" y="-2" width="18" height="4" rx="2" />
			<rect x="17" y="2" width="3.5" height="5" rx="1" />
			<rect x="21" y="2" width="3" height="3.5" rx="1" />
		</g>
	);
}

/** The gate across the line where calls leave: two posts either side of it and a beam over them, on the room's grid.
 * Its back post is drawn under the line and its front post and beam over it. */
function Gate({ P, part }: { P: P3; part: "back" | "front" }) {
	const post = 0.32;
	const tall = 1.7;
	if (part === "back") return <Prism P={P} x={-post / 2} y={-0.9 - post / 2} z={0} w={post} d={post} h={tall} cls="iso-gate" />;
	return (
		<>
			<Prism P={P} x={-post / 2} y={0.9 - post / 2} z={0} w={post} d={post} h={tall} cls="iso-gate" />
			<Prism P={P} x={-post / 2 - 0.04} y={-0.9 - post / 2 - 0.04} z={tall} w={post + 0.08} d={1.8 + post + 0.08} h={0.28} cls="iso-gate" />
		</>
	);
}

/** The room: machines in rows on one floor, their calls along the floor to the gate, out with the real key. */
export function MachineRoom({ bays, lit, open, big, host = "api.github.com" }: { bays: Bay[]; lit: Set<string>; open?: boolean; big?: boolean; host?: string }) {
	const narrow = useNarrow();
	const s = big ? (narrow ? 30 : 50) : narrow ? 20 : 26;
	const gap = 34;
	const maxRow = narrow ? 340 : 780;
	// Each machine's width on screen, then greedy rows.
	const sized = bays.map((b) => {
		const f = footprint(b.cells.length);
		return { b, f, w: (f.w + f.d) * C * s };
	});
	const rows: (typeof sized)[] = [];
	for (const m of sized) {
		const row = rows[rows.length - 1];
		const used = row ? row.reduce((a, r) => a + r.w + gap, 0) : Infinity;
		if (!row || used + m.w > maxRow) rows.push([m]);
		else row.push(m);
	}
	const pad = 16;
	const named = !narrow && bays.some((b) => b.name);
	const label = named ? 30 : 0;
	let y = pad;
	const drawn: { P: P3; b: Bay; f: ReturnType<typeof footprint>; left: number; bottom: number; back: V }[] = [];
	const labelY: number[] = [];
	let widest = 0;
	for (const row of rows) {
		const deep = Math.max(...row.map((m) => (m.f.w + m.f.d) * 0.5 * s));
		const up = (H + 0.55 + 0.9) * s;
		const oy = y + up;
		let x = pad;
		for (const m of row) {
			const ox = x + m.f.d * C * s;
			const P = iso(s, ox, oy);
			drawn.push({ P, b: m.b, f: m.f, left: x, bottom: oy + (m.f.w + m.f.d) * 0.5 * s, back: P(m.f.w / 2, 0, 0) });
			x += m.w + gap;
		}
		widest = Math.max(widest, x - gap);
		labelY.push(oy + deep + 24);
		y = oy + deep + label + (narrow ? 14 : 18);
	}
	// The floor line each row's calls run along: just behind the row, to the gate on the right.
	const gateX = widest + (narrow ? 34 : 56);
	const busYs = rows.map((_, i) => {
		const ms = drawn.filter((d) => rows[i].some((r) => r.b === d.b));
		return Math.min(...ms.map((m) => m.back[1])) - s * 0.9;
	});
	const gateY = busYs[0];
	const outX = gateX + (narrow ? 70 : 220);
	const W = outX + (narrow ? 8 : 16);
	// The gate and its key stand above the first row's floor line: the picture starts at their top.
	const top = Math.min(0, gateY - 2.75 * s - 10);
	const Hh = y - (narrow ? 6 : 10) - top;
	return (
		<svg class="iso-room" viewBox={`0 ${top.toFixed(0)} ${W.toFixed(0)} ${Hh.toFixed(0)}`} width={W.toFixed(0)} height={Hh.toFixed(0)} aria-hidden="true">
			{/* Calls: from each machine's back, along the floor, to the gate. */}
			<g class="iso-calls">
				{drawn.map((m, i) => {
					const row = rows.findIndex((r) => r.some((q) => q.b === m.b));
					const by = busYs[row];
					// Along -y from the machine's back until the row's floor line (up and to the right on screen).
					const t = (m.back[1] - by) / (0.5 * s);
					const turn: V = [m.back[0] + t * C * s, by];
					return <polyline key={i} points={pts([m.back, turn, [gateX - 14, by], [gateX - 14, gateY]])} />;
				})}
			</g>
			{drawn.map((m) => (
				<Machine key={m.b.id} P={m.P} bay={m.b} lit={lit} open={open} />
			))}
			{named &&
				drawn.map((m) => (
					<text key={`t-${m.b.id}`} class="iso-label" x={m.left} y={labelY[rows.findIndex((r) => r.some((q) => q.b === m.b))]}>
						<tspan class="iso-name">{m.b.name}</tspan>
						<tspan dx="8">{m.b.cells.length}</tspan>
					</text>
				))}
			{/* The gate: two posts and a beam across the line, the key swapped in it; the call leaves lit. */}
			<Gate P={iso(s, gateX - 14, gateY)} part="back" />
			<line class="iso-out" x1={gateX - 14} y1={gateY} x2={outX - 6} y2={gateY} />
			<path class="iso-arrow" d={`M${outX - 12} ${gateY - 6} L${outX - 2} ${gateY} L${outX - 12} ${gateY + 6} Z`} />
			<Gate P={iso(s, gateX - 14, gateY)} part="front" />
			<Key x={gateX - 22} y={gateY - 2.6 * s} />
			{(!narrow || big) && (
				<text class="iso-label iso-host" x={gateX + 46} y={gateY - 12}>
					{host}
				</text>
			)}
		</svg>
	);
}
