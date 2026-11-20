import { test } from "node:test";
import assert from "node:assert/strict";
import { formatLocal, minuteOptions, monthGrid, parseLocal, shiftMonth, whenText } from "./time-picker-view.ts";

test("a datetime-local value reads into its parts and back, and nonsense reads as nothing", () => {
	assert.deepEqual(parseLocal("2026-12-05T18:07"), { year: 2026, month: 12, day: 5, hour: 18, minute: 7 });
	assert.equal(formatLocal({ year: 2026, month: 1, day: 9, hour: 7, minute: 5 }), "2026-01-09T07:05");
	assert.equal(parseLocal("tomorrow"), null);
	assert.equal(parseLocal("2026-13-40T25:00"), null);
});

test("a month is six weeks from Monday, with the days of the months either side marked as outside", () => {
	const g = monthGrid(2026, 12);
	assert.equal(g.length, 6);
	assert.ok(g.every((w) => w.length === 7));
	// 1 December 2026 is a Tuesday: the grid starts on Monday 30 November.
	assert.deepEqual(g[0][0], { year: 2026, month: 11, day: 30, inMonth: false });
	assert.deepEqual(g[0][1], { year: 2026, month: 12, day: 1, inMonth: true });
	assert.equal(g.flat().filter((d) => d.inMonth).length, 31);
	// February 2027 starts on a Monday, so its first cell is the 1st.
	assert.deepEqual(monthGrid(2027, 2)[0][0], { year: 2027, month: 2, day: 1, inMonth: true });
});

test("moving a month crosses the year", () => {
	assert.deepEqual(shiftMonth(2026, 12, 1), { year: 2027, month: 1 });
	assert.deepEqual(shiftMonth(2026, 1, -1), { year: 2025, month: 12 });
	assert.deepEqual(shiftMonth(2026, 6, 0), { year: 2026, month: 6 });
});

test("minutes come in fives, and a minute off the step is kept so the current value always shows", () => {
	assert.equal(minuteOptions(0).length, 12);
	assert.deepEqual(minuteOptions(10).slice(0, 3), [0, 5, 10]);
	assert.deepEqual(minuteOptions(7).slice(0, 4), [0, 5, 7, 10]);
	assert.equal(minuteOptions(7).length, 13);
});

test("the button names the day and time in words", () => {
	assert.equal(whenText({ year: 2026, month: 12, day: 5, hour: 18, minute: 7 }), "Sat 5 Dec 2026, 18:07");
});
