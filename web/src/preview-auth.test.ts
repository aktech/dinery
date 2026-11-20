import assert from "node:assert/strict";
import { test } from "node:test";
import { backTo, findPreview, parsePreviewAsk, tooManyTries } from "./preview-auth.ts";
import type { PreviewSource } from "./preview-auth.ts";

const HOST = "3000-k3x9ab2q.preview.example.net";
const T = "0123456789abcdef";

/** The app's machines: `sources`, with the fleet's list in or not. */
const fleet = (sources: PreviewSource[], fleetKnown = true) => ({ states: new Map(sources.map((x, i) => [String(i), x])), fleetKnown });

const machine = (over: Partial<PreviewSource> = {}): PreviewSource => ({
	machine: { id: "m1", name: "box", relay: "" },
	synced: true,
	previews: { path: "domain", domain: "preview.example.net" },
	workspaces: [{ id: "k3x9ab2q", ports: [3000] }],
	...over,
});

test("the address the preview server sent: its host and the path to come back to", () => {
	assert.deepEqual(parsePreviewAsk(`?host=${HOST}&path=%2Fdocs%3Fx%3D1`), { host: HOST, path: "/docs?x=1" });
	assert.deepEqual(parsePreviewAsk(`?host=3000-K3X9AB2Q.Preview.Example.net`), { host: HOST, path: "/" });
	// Only a path on the preview's own host is a place to come back to.
	for (const p of ["//evil.example.com/", "https://evil.example.com/", "/\\evil.example.com", "/a\nb", "/__dine/open?t=00"]) {
		assert.deepEqual(parsePreviewAsk(`?host=${HOST}&path=${encodeURIComponent(p)}`), { host: HOST, path: "/" }, p);
	}
	for (const h of ["", "evil.example.com", "3000-k3x9ab2q.preview.example.net:8443", "3000-k3x9ab2q.preview.example.net/x", "user@3000-k3x9ab2q.preview.example.net", "03000-k3x9ab2q.preview.example.net", "99999-k3x9ab2q.preview.example.net"]) {
		assert.equal(parsePreviewAsk(`?host=${encodeURIComponent(h)}`), null, h);
	}
});

test("a port a sandbox of the fleet serves under its machine's preview domain is found", () => {
	const m = machine();
	assert.deepEqual(findPreview({ host: HOST, path: "/" }, fleet([machine({ machine: { id: "m0", name: "other", relay: "" }, workspaces: [] }), m])), {
		kind: "found",
		machine: m.machine,
		workspace: "k3x9ab2q",
		port: 3000,
	});
});

test("anything else is refused once every machine has listed its sandboxes", () => {
	const refused = (sources: PreviewSource[], host = HOST) => {
		const r = findPreview({ host, path: "/" }, fleet(sources));
		assert.equal(r.kind, "refuse", JSON.stringify(r));
		return r.kind === "refuse" ? r.why : "";
	};
	// A sandbox this person cannot see, or that is gone.
	assert.match(refused([machine({ workspaces: [] })]), /not one of yours/);
	// A port nothing serves.
	assert.match(refused([machine({ workspaces: [{ id: "k3x9ab2q", ports: [8000] }] })]), /Nothing is serving on port 3000/);
	// The same sandbox id under another domain than its machine's.
	assert.match(refused([machine()], "3000-k3x9ab2q.evil.example.com"), /not a preview address of your machines/);
	assert.match(refused([machine({ previews: { path: "lan" } })]), /not a preview address of your machines/);
});

test("a machine that has not listed its sandboxes yet is waited for", () => {
	assert.equal(findPreview({ host: HOST, path: "/" }, fleet([machine({ synced: false, workspaces: [] })])).kind, "wait");
	assert.equal(findPreview({ host: HOST, path: "/" }, fleet([machine({ synced: false, previews: undefined, workspaces: [] })])).kind, "wait");
});

test("nothing is refused before the fleet's machines are listed: the sandbox may be on one not shown yet", () => {
	// The web app on the control plane has heard from its own machine only.
	const cp = machine({ machine: { id: "m0", name: "cp", relay: "" }, workspaces: [{ id: "a1b2c3d4", ports: [3000] }] });
	assert.equal(findPreview({ host: HOST, path: "/" }, fleet([cp], false)).kind, "wait");
	// Then the fleet names the worker, which has not listed its sandboxes yet.
	const worker = machine({ synced: false, workspaces: [] });
	assert.equal(findPreview({ host: HOST, path: "/" }, fleet([cp, worker])).kind, "wait");
	// Once it has, its sandbox is found.
	assert.equal(findPreview({ host: HOST, path: "/" }, fleet([cp, machine()])).kind, "found");
});

test("a refusal names each machine asked and why it is not there", () => {
	const cp = machine({ machine: { id: "m0", name: "cp", relay: "" }, workspaces: [{ id: "a1b2c3d4", ports: [3000] }] });
	const worker = machine({ machine: { id: "m1", name: "worker", relay: "" }, workspaces: [] });
	const home = machine({ machine: { id: "m2", name: "home", relay: "" }, previews: { path: "lan" } });
	const old = machine({ machine: { id: "m3", name: "old", relay: "" }, previews: undefined });
	const r = findPreview({ host: HOST, path: "/" }, fleet([cp, worker, home, old]));
	assert.equal(r.kind, "refuse");
	const why = r.kind === "refuse" ? r.why : "";
	assert.match(why, /Sandbox k3x9ab2q is not one of yours, or it is gone/);
	assert.match(why, /cp: not among the 1 sandbox it shows you/);
	assert.match(why, /worker: not among the 0 sandboxes it shows you/);
	assert.match(why, /home: its previews open on its home network, not at preview\.example\.net/);
	assert.match(why, /old: too old to say where its previews open/);
});

test("a wait says what it waits for, for the page to say if it never comes", () => {
	const cp = machine({ machine: { id: "m0", name: "cp", relay: "" }, workspaces: [] });
	const waiting = (sources: PreviewSource[], fleetKnown: boolean) => {
		const r = findPreview({ host: HOST, path: "/" }, fleet(sources, fleetKnown));
		assert.equal(r.kind, "wait");
		return r.kind === "wait" ? r.on : "";
	};
	assert.match(waiting([cp], false), /the list of your fleet's machines/);
	assert.match(waiting([cp, machine({ machine: { id: "m1", name: "worker", relay: "" }, synced: false, workspaces: [], error: "cannot reach worker: timed out" })], true), /worker \(cannot reach worker: timed out\)/);
});

test("back to the machine's link, then the page asked for", () => {
	const link = `https://${HOST}/__dine/open?t=${T}`;
	assert.equal(backTo(link, { host: HOST, path: "/docs?x=1" }), `${link}&next=%2Fdocs%3Fx%3D1`);
	assert.equal(backTo(link, { host: HOST, path: "/" }), link);
	// A link to anywhere else is never followed.
	assert.equal(backTo(`https://3000-k3x9ab2q.evil.example.com/__dine/open?t=${T}`, { host: HOST, path: "/" }), null);
	assert.equal(backTo(`https://${HOST}/__dine/open?t=${T}#x`, { host: HOST, path: "/" }), null);
});

test("a browser that keeps coming back has not kept the preview's cookie", () => {
	assert.deepEqual(tooManyTries([], 1000), { tries: [1000], stop: false });
	assert.deepEqual(tooManyTries([1000, 2000], 3000), { tries: [1000, 2000, 3000], stop: true });
	// Tries older than a minute are forgotten.
	assert.deepEqual(tooManyTries([1000, 2000], 70_000), { tries: [70_000], stop: false });
});
