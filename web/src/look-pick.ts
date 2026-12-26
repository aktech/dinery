// Which design direction the demo shows: ?look=N in the address, else the one this browser chose, else the first.
// Directions count from 1; the keys 1 to 3 pick one.

const valid = (v: string | null, count: number) => {
	if (v === null || !/^\d+$/.test(v)) return null;
	const n = Number(v);
	return n >= 1 && n <= count ? n : null;
};

export function lookFrom(search: string, stored: string | null, count: number): number {
	return valid(new URLSearchParams(search).get("look"), count) ?? valid(stored, count) ?? 1;
}

export function lookForKey(key: string, count: number): number | null {
	return /^\d$/.test(key) ? valid(key, count) : null;
}
