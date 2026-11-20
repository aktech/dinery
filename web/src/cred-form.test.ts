import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { credAddRequest, formProblem, type CredForm } from "./cred-form.ts";
import { CRED_KINDS } from "./cred-presets.ts";

const cases = JSON.parse(readFileSync(new URL("./cred-add-cases.json", import.meta.url), "utf8"));

test("the form sends dined what `dine cred add` sends for the same credential", () => {
	for (const c of cases.requests) assert.deepEqual(credAddRequest(c.form), c.request, `dine cred add ${c.cli.join(" ")}`);
});

test("every kind in the Kind list has a case that `dine cred add` agrees with", () => {
	const covered = new Set(cases.requests.map((c: { form: CredForm }) => c.form.kind));
	assert.deepEqual(
		CRED_KINDS.map((k) => k.value).filter((k) => !covered.has(k)),
		[],
	);
});

test("the form refuses exactly what dined refuses, at the field that is wrong", () => {
	for (const c of cases.checks) {
		const form: CredForm = { kind: "custom", name: c.name, env: c.env, hosts: c.hosts.join(", "), headers: c.headers.join(", "), value: "v" };
		assert.equal(formProblem(form)?.field ?? null, c.ok ? null : c.field, JSON.stringify(c));
	}
});

test("a value is needed unless the stored one is kept", () => {
	const form: CredForm = { kind: "custom", name: "ci", env: "CI_TOKEN", hosts: "ci.example.com", headers: "", value: " " };
	assert.equal(formProblem(form)?.field, "value");
	assert.equal(formProblem({ ...form, keep: true }), null);
});

test("host names are checked as dined stores them, in lower case", () => {
	const form: CredForm = { kind: "custom", name: "ci", env: "CI_TOKEN", hosts: "CI.Example.com", headers: "", value: "v" };
	assert.equal(formProblem(form), null);
});
