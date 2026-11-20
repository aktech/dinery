import { test } from "node:test";
import assert from "node:assert/strict";
import { meterTone, meterWidth } from "./meter-view.ts";

test("a meter fills in the theme's colour, amber from 80% and red from 95%", () => {
	assert.deepEqual([0, 0.03, 0.799, 0.8, 0.949, 0.95, 1, 1.4].map(meterTone), ["ok", "ok", "ok", "warn", "warn", "danger", "danger", "danger"]);
});

test("its fill is the value as a percent, kept inside the track", () => {
	assert.deepEqual([0, 0.03, 0.4567, 1, 1.4, -0.2, Number.NaN].map(meterWidth), ["0%", "3%", "45.7%", "100%", "100%", "0%", "0%"]);
});
