// Which noisy gradient the demo shows: ?grad=N in the address, else the one saved, else 101 (the chosen ember to teal wash). 0 is the first
// pass's own fields.

const valid = (v: string | null, count: number) => {
	if (v === null || !/^\d+$/.test(v)) return null;
	const n = Number(v);
	return n <= count ? n : null;
};

export function gradFrom(search: string, stored: string | null, count: number): number {
	return valid(new URLSearchParams(search).get("grad"), count) ?? valid(stored, count) ?? 101;
}
