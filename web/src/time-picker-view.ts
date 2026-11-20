// The logic behind the time and date pickers (time-picker.tsx): the
// datetime-local value they keep, a month as six weeks from Monday, and the
// minutes they offer.

export interface Local {
	year: number;
	month: number;
	day: number;
	hour: number;
	minute: number;
}

export interface Cell {
	year: number;
	month: number;
	day: number;
	inMonth: boolean;
}

const pad = (n: number) => String(n).padStart(2, "0");
const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** A datetime-local value ("2026-12-05T18:07") as its parts; null when it is not one. */
export function parseLocal(v: string): Local | null {
	const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(v);
	if (!m) return null;
	const [year, month, day, hour, minute] = m.slice(1).map(Number);
	if (month < 1 || month > 12 || day < 1 || day > 31 || hour > 23 || minute > 59) return null;
	return { year, month, day, hour, minute };
}

export function formatLocal(l: Local): string {
	return `${l.year}-${pad(l.month)}-${pad(l.day)}T${pad(l.hour)}:${pad(l.minute)}`;
}

/** The month (1 to 12) `delta` months away, across years. */
export function shiftMonth(year: number, month: number, delta: number): { year: number; month: number } {
	const i = year * 12 + (month - 1) + delta;
	return { year: Math.floor(i / 12), month: (i % 12) + 1 };
}

/** The month as six weeks, Monday first; days of the months either side fill the edges. */
export function monthGrid(year: number, month: number): Cell[][] {
	const first = new Date(year, month - 1, 1);
	// Monday is the first column: Sunday (0) is the seventh.
	const lead = (first.getDay() + 6) % 7;
	const weeks: Cell[][] = [];
	for (let w = 0; w < 6; w++) {
		const week: Cell[] = [];
		for (let d = 0; d < 7; d++) {
			const at = new Date(year, month - 1, 1 - lead + w * 7 + d);
			week.push({ year: at.getFullYear(), month: at.getMonth() + 1, day: at.getDate(), inMonth: at.getMonth() === month - 1 });
		}
		weeks.push(week);
	}
	return weeks;
}

/** Minutes in fives, with `current` added when it is not one of them. */
export function minuteOptions(current: number): number[] {
	const fives = Array.from({ length: 12 }, (_, i) => i * 5);
	return fives.includes(current) ? fives : [...fives, current].sort((a, b) => a - b);
}

/** "Sat 5 Dec 2026, 18:07". */
export function whenText(l: Local): string {
	const day = DAYS[new Date(l.year, l.month - 1, l.day).getDay()];
	return `${day} ${l.day} ${MONTHS[l.month - 1]} ${l.year}, ${pad(l.hour)}:${pad(l.minute)}`;
}
