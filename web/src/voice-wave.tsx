// The voice bar's live waves: the microphone's level while the owner talks,
// the speech's level in the accent colour while dine speaks, a slow breath
// while the agent works. A plain level bar when motion is reduced.

import { useEffect, useRef } from "preact/hooks";
import { useMedia } from "./ui";
import type { VoicePhase } from "./voice-session";

export type Levels = () => { mic: number; out: number };

/** Smooth sine waves, three layers, their height following `level`. */
function draw(c: CanvasRenderingContext2D, w: number, h: number, t: number, amp: number, color: string) {
	c.clearRect(0, 0, w, h);
	const mid = h / 2;
	const layers = [
		{ k: 1.6, speed: 1.4, a: 1, alpha: 0.9, width: 2 },
		{ k: 2.3, speed: -1.0, a: 0.65, alpha: 0.45, width: 1.5 },
		{ k: 3.1, speed: 2.1, a: 0.4, alpha: 0.25, width: 1.25 },
	];
	c.strokeStyle = color;
	for (const l of layers) {
		c.globalAlpha = l.alpha;
		c.lineWidth = l.width;
		c.beginPath();
		for (let x = 0; x <= w; x += 2) {
			const u = x / w;
			// Tapered at both ends, so the waves rise from a flat line.
			const env = Math.sin(Math.PI * u) ** 2;
			const y = mid + Math.sin(u * Math.PI * 2 * l.k + t * l.speed) * env * amp * l.a * (mid - 2);
			if (x === 0) c.moveTo(x, y);
			else c.lineTo(x, y);
		}
		c.stroke();
	}
	c.globalAlpha = 1;
}

/** 0 to 1 from a speech RMS level, which seldom passes 0.3. */
const loud = (rms: number) => Math.min(1, Math.sqrt(Math.max(0, rms) / 0.25));

export function VoiceWave({ phase, levels }: { phase: VoicePhase; levels: Levels }) {
	const canvas = useRef<HTMLCanvasElement>(null);
	const bar = useRef<HTMLSpanElement>(null);
	const still = useMedia("(prefers-reduced-motion: reduce)");
	const phaseRef = useRef(phase);
	phaseRef.current = phase;
	useEffect(() => {
		let raf = 0;
		let amp = 0;
		let last = performance.now();
		let t = 0;
		const frame = (now: number) => {
			raf = requestAnimationFrame(frame);
			const dt = Math.min(0.05, (now - last) / 1000);
			last = now;
			const p = phaseRef.current;
			const l = levels();
			const speaking = p === "speaking";
			const thinking = p === "working" || p === "sending" || p === "starting";
			const target = speaking ? loud(l.out) : thinking ? 0.12 + 0.06 * Math.sin(now / 600) : loud(l.mic);
			// Rise fast, settle slowly: speech looks alive, silence goes calm.
			amp += (target - amp) * (target > amp ? 0.35 : 0.08);
			t += dt * (thinking ? 1.2 : 3 + amp * 4);
			if (still) {
				if (bar.current) bar.current.style.transform = `scaleX(${Math.max(0.02, amp)})`;
				return;
			}
			const el = canvas.current;
			const c = el?.getContext("2d");
			if (!el || !c) return;
			const dpr = window.devicePixelRatio || 1;
			const w = el.clientWidth;
			const h = el.clientHeight;
			if (el.width !== Math.round(w * dpr) || el.height !== Math.round(h * dpr)) {
				el.width = Math.round(w * dpr);
				el.height = Math.round(h * dpr);
			}
			c.setTransform(dpr, 0, 0, dpr, 0, 0);
			const css = getComputedStyle(el);
			const color = css.getPropertyValue(speaking ? "--accent" : "--ink").trim() || "#888";
			draw(c, w, h, t, Math.max(0.03, amp), color);
		};
		raf = requestAnimationFrame(frame);
		return () => cancelAnimationFrame(raf);
	}, [still, levels]);
	return still ? (
		<span class={`voice-level${phase === "speaking" ? " speaking" : ""}`} aria-hidden="true">
			<span ref={bar} />
		</span>
	) : (
		<canvas ref={canvas} class="voice-wave" aria-hidden="true" />
	);
}
