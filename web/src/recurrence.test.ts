import { test } from "node:test";
import assert from "node:assert/strict";
import { describe, fromCron, toCron, type Recurrence } from "./recurrence.ts";

test("the friendly choices write cron", () => {
	const cases: [Recurrence, string][] = [
		[{ every: "weekday", hour: 9, minute: 0 }, "0 9 * * 1-5"],
		[{ every: "day", hour: 7, minute: 30 }, "30 7 * * *"],
		[{ every: "week", days: [1, 3], hour: 18, minute: 5 }, "5 18 * * 1,3"],
		[{ every: "month", day: 1, hour: 9, minute: 0 }, "0 9 1 * *"],
		[{ every: "hour", minute: 15 }, "15 * * * *"],
		[{ every: "minutes", step: 10 }, "*/10 * * * *"],
	];
	for (const [r, cron] of cases) assert.equal(toCron(r), cron);
});

test("cron the editor wrote reads back as the same choice; other cron stays custom", () => {
	for (const cron of ["0 9 * * 1-5", "30 7 * * *", "5 18 * * 1,3", "0 9 1 * *", "15 * * * *", "*/10 * * * *"]) {
		assert.equal(toCron(fromCron(cron)), cron);
	}
	assert.deepEqual(fromCron("0 9 * * 1-5"), { every: "weekday", hour: 9, minute: 0 });
	assert.deepEqual(fromCron("0 9,17 * 6 *"), { every: "custom", cron: "0 9,17 * 6 *" });
	assert.deepEqual(fromCron("nonsense"), { every: "custom", cron: "nonsense" });
});

test("a plain-English line says when it runs", () => {
	assert.equal(describe("0 9 * * 1-5"), "Every weekday at 9:00");
	assert.equal(describe("30 7 * * *"), "Every day at 7:30");
	assert.equal(describe("5 18 * * 1,3"), "Every Monday and Wednesday at 18:05");
	assert.equal(describe("0 9 1 * *"), "On day 1 of every month at 9:00");
	assert.equal(describe("15 * * * *"), "Every hour at :15");
	assert.equal(describe("*/10 * * * *"), "Every 10 minutes");
	assert.equal(describe("0 9,17 * 6 *"), "Cron 0 9,17 * 6 *");
});
