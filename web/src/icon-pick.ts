// Which icon set the app draws: ?icons=N in the address, else the one this browser chose, else the default. Sets
// count from 1; the keys 1 to 9 pick the first nine and 0 the tenth.

const valid = (v: string | null, count: number) => {
	if (v === null || !/^\d+$/.test(v)) return null;
	const n = Number(v);
	return n >= 1 && n <= count ? n : null;
};

export function iconsFrom(search: string, stored: string | null, count: number, fallback: number): number {
	return valid(new URLSearchParams(search).get("icons"), count) ?? valid(stored, count) ?? fallback;
}

export function iconsForKey(key: string, count: number): number | null {
	if (!/^\d$/.test(key)) return null;
	const n = key === "0" ? 10 : Number(key);
	return n <= count ? n : null;
}
