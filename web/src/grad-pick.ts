// Which noisy gradient the demo shows: ?grad=N in the address, else the one saved, else the first. 0 is the first
// pass's own fields.

const valid = (v: string | null, count: number) => {
	if (v === null || !/^\d+$/.test(v)) return null;
	const n = Number(v);
	return n <= count ? n : null;
};

export function gradFrom(search: string, stored: string | null, count: number): number {
	return valid(new URLSearchParams(search).get("grad"), count) ?? valid(stored, count) ?? 1;
}

/** One step forward or back, round the ends (0, the first pass, sits before 1). */
export function stepGrad(n: number, d: number, count: number): number {
	return (((n + d) % (count + 1)) + count + 1) % (count + 1) || (d < 0 ? count : 1);
}
