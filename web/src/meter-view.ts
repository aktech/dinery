// The one meter every resource bar in the app draws (meter.tsx): how full it reads and the colour that says so.

export type MeterTone = "ok" | "warn" | "danger";

/** From these fractions a meter's fill turns amber, then red. */
const WARN = 0.8;
const DANGER = 0.95;

export function meterTone(fraction: number): MeterTone {
	return fraction >= DANGER ? "danger" : fraction >= WARN ? "warn" : "ok";
}

/** The fill's width: the fraction as a percent to one decimal, never outside the track. */
export function meterWidth(fraction: number): string {
	const f = Number.isFinite(fraction) ? Math.min(Math.max(fraction, 0), 1) : 0;
	return `${Math.round(f * 1000) / 10}%`;
}
