// Which design direction the demo shows: ?look=N in the address, else the one this browser chose, else the default.
// Directions count from 1; the digit keys pick one.

const valid = (v: string | null, count: number) => {
	if (v === null || !/^\d+$/.test(v)) return null;
	const n = Number(v);
	return n >= 1 && n <= count ? n : null;
};

export function lookFrom(search: string, stored: string | null, count: number, fallback = 1): number {
	return valid(new URLSearchParams(search).get("look"), count) ?? valid(stored, count) ?? fallback;
}

export function lookForKey(key: string, count: number): number | null {
	return /^\d$/.test(key) ? valid(key, count) : null;
}

/** A choice as this browser keeps it: stamped with the set of directions it was made in. */
export const toSet = (n: number, set: string) => `${set}:${n}`;

/** The kept choice, or null when it was made in an older set (or kept before choices were stamped). */
export function fromSet(stored: string | null, set: string): string | null {
	if (stored === null) return null;
	const at = stored.lastIndexOf(":");
	return at > 0 && stored.slice(0, at) === set ? stored.slice(at + 1) : null;
}
