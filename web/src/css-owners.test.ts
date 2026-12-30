// One class, one meaning: a class is styled on its own (`.name`, or `.name` with pseudo-classes) by one stylesheet
// only. Each page loads its own sheets, so two components that pick the same name look fine apart and break each
// other once both sheets are in the page: the Network page's drawer (`position: fixed`) once turned every row
// detail in an agent's Network tab into a drawer. The exceptions are the motion layer (motion.css adds animation
// and transitions to every surface) and the classes in SHARED, each with the reason two sheets style it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { classRules, sharedClasses } from "./css-owners.ts";

test("a class rule is a selector of one class, with or without plain pseudo-classes, at any @media or @container depth", () => {
	const css = `
		/* .commented { color: red } */
		.a { color: red; }
		.b:hover, .c::before { content: "{ .not-a-rule }"; }
		.d .e, .f.g, :is(.h, .i), .j > span { color: blue; }
		@media (max-width: 760px) { .k { display: none } }
		@container (min-width: 1px) { @media (hover: hover) { .l:hover { opacity: 0 } } }
		.m:has(.n), .o:not(.p) { color: red; }
		@keyframes spin { from { transform: none } }
	`;
	assert.deepEqual(
		classRules(css).map((r) => [r.cls, r.props]),
		[
			["a", ["color"]],
			["b", ["content"]],
			["c", ["content"]],
			["k", ["display"]],
			["l", ["opacity"]],
		],
	);
});

test("a class styled in two sheets is reported once, with both sheets", () => {
	const found = sharedClasses({
		"one.css": ".x { color: red } .only-one { color: red }",
		"two.css": ".x { position: fixed } .x:hover { color: blue }",
	});
	assert.deepEqual(found, [{ cls: "x", sheets: ["one.css", "two.css"] }]);
});

test("the motion layer may animate another sheet's class but not restyle it", () => {
	const sheets = {
		"styles.css": ".x { color: red } .y { color: red }",
		"motion.css": ".x { transition: opacity 1s; animation: in 1s; transform-origin: top } .y { position: fixed }",
	};
	assert.deepEqual(sharedClasses(sheets), [{ cls: "y", sheets: ["motion.css", "styles.css"] }]);
});

test("a class in the allowlist may be styled by the sheets it names, and only those", () => {
	const sheets = { "a.css": ".x { color: red }", "b.css": ".x { color: blue }", "c.css": ".x { color: green }" };
	assert.deepEqual(sharedClasses(sheets, { x: ["a.css", "b.css"] }), [{ cls: "x", sheets: ["a.css", "b.css", "c.css"] }]);
	assert.deepEqual(sharedClasses(sheets, { x: ["a.css", "b.css", "c.css"] }), []);
});

/** Classes two sheets style on purpose: the sheets, and why. */
const SHARED: Record<string, { sheets: string[]; why: string }> = {
	"ag-table": { sheets: ["styles.css", "motion.css"], why: "rows that leave are laid over the list as they go: the list is their containing block" },
	"dock-tabs": { sheets: ["styles.css", "motion.css"], why: "the underline that slides to the chosen tab is the tab row's ::after" },
	"arts-tile": { sheets: ["artifacts-page.css", "riso.css"], why: "riso.css draws one face for every tile (a machine's OS, an artifact's kind, a workflow) over each page's own sizing" },
	"fleet-title": { sheets: ["riso.css", "styles.css"], why: "riso.css sets every title's weight for its face, Gabarito, which the weight tokens do not name" },
	"def-icon": { sheets: ["riso.css", "workflows.css"], why: "riso.css draws one face for every tile (a machine's OS, an artifact's kind, a workflow) over each page's own sizing" },
};

test("no class is styled by two stylesheets under web/src", () => {
	const dir = new URL(".", import.meta.url);
	const sheets = Object.fromEntries(
		readdirSync(dir)
			.filter((f) => f.endsWith(".css"))
			.map((f) => [f, readFileSync(new URL(f, dir), "utf8")]),
	);
	const allow = Object.fromEntries(Object.entries(SHARED).map(([cls, s]) => [cls, s.sheets]));
	const found = sharedClasses(sheets, allow).map((s) => `.${s.cls} in ${s.sheets.join(" and ")}`);
	assert.deepEqual(found, [], "give each component its own class names, or list the class in SHARED with the reason");
});
