import { test } from "node:test";
import assert from "node:assert/strict";
import { toastEdge, withToast } from "./toast-edge.ts";

test("a toast for a control in the lower half of the screen shows at the top", () => {
	assert.equal(toastEdge(700, 860), "top");
});

test("a toast for a control in the upper half shows at the bottom", () => {
	assert.equal(toastEdge(200, 860), "bottom");
});

test("with no control to go by, a toast shows at the bottom", () => {
	assert.equal(toastEdge(null, 860), "bottom");
});

test("a toast saying what one already showing says replaces it instead of stacking under it", () => {
	const showing = [{ id: 1, text: "Could not dictate: no microphone" }, { id: 2, text: "Copied" }];
	assert.deepEqual(withToast(showing, { id: 3, text: "Could not dictate: no microphone" }), [{ id: 2, text: "Copied" }, { id: 3, text: "Could not dictate: no microphone" }]);
});

test("at most three toasts show; the oldest goes", () => {
	const showing = [1, 2, 3].map((id) => ({ id, text: `t${id}` }));
	assert.deepEqual(withToast(showing, { id: 4, text: "t4" }).map((t) => t.id), [2, 3, 4]);
});
