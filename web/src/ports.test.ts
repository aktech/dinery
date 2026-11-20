import { test } from "node:test";
import assert from "node:assert/strict";
import { CLOSED_MS, NEW_MS, nextPortChange, portEntries, portFailure, portNews, trackPorts, type PortEntry } from "./ports.ts";
import type { PortInfo, WorkspaceInfo } from "./types";

const ws = (ports: number[], port_info?: PortInfo[], browser_port: number | null = null): WorkspaceInfo => ({
	id: "w1",
	name: "web",
	state: "running",
	detail: null,
	projects: ["web"],
	agents: [],
	ports,
	port_info,
	browser_port,
	policy: { network: { allowlist: false, allow: [], deny: [] }, credentials: [], mounts: [], cpus: 1, memory_mib: 512 },
});

test("web pages come first in port order, then ports that are not pages, without the sandbox browser's own port", () => {
	const w = ws(
		[8000, 5432, 3000, 9222, 6379],
		[
			{ port: 8000, title: "Docs", kind: "http" },
			{ port: 5432, title: null, kind: "other" },
			{ port: 3000, title: "Acme checkout", kind: "http" },
			{ port: 6379, title: null, kind: "other" },
		],
		9222,
	);
	assert.deepEqual(
		portEntries(w).map((p) => [p.port, p.kind]),
		[
			[3000, "http"],
			[8000, "http"],
			[5432, "other"],
			[6379, "other"],
		],
	);
});

test("a page's title is shown trimmed, and a blank title counts as none", () => {
	const w = ws([3000, 8000], [
		{ port: 3000, title: "  Acme checkout ", kind: "http" },
		{ port: 8000, title: "   ", kind: "http" },
	]);
	assert.deepEqual(portEntries(w).map((p) => p.title), ["Acme checkout", null]);
});

test("a machine too old to say what a port serves still offers every port as openable", () => {
	const e = portEntries(ws([5173, 3000]));
	assert.deepEqual(e.map((p) => [p.port, p.kind, p.title, p.openable]), [
		[3000, "unknown", null, true],
		[5173, "unknown", null, true],
	]);
});

test("only ports that answer like HTTP open as pages", () => {
	const e = portEntries(ws([3000, 5432], [
		{ port: 3000, title: null, kind: "http" },
		{ port: 5432, title: null, kind: "other" },
	]));
	assert.deepEqual(e.map((p) => [p.port, p.openable]), [
		[3000, true],
		[5432, false],
	]);
});

const T = 1_800_000_000_000;
const page = (port: number, title: string | null = null): PortEntry => ({ port, title, kind: "http", openable: true });
const shown = (ports: ReturnType<typeof trackPorts>) => ports.map((p) => [p.port, p.state]);

test("ports already open when the screen opens are not announced as new; one that opens later is", () => {
	const first = trackPorts(null, [page(3000)], T);
	assert.deepEqual(shown(first), [[3000, "open"]]);
	const later = trackPorts(first, [page(3000), page(5173, "Vite")], T + 2000);
	assert.deepEqual(shown(later), [
		[3000, "open"],
		[5173, "new"],
	]);
});

test("a new port stops being marked new after ten seconds", () => {
	let t = trackPorts(null, [], T);
	t = trackPorts(t, [page(5173)], T + 1000);
	assert.deepEqual(shown(trackPorts(t, [page(5173)], T + 10_999)), [[5173, "new"]]);
	assert.deepEqual(shown(trackPorts(t, [page(5173)], T + 11_000)), [[5173, "open"]]);
});

test("a port that closes stays listed as closed for five seconds, then goes", () => {
	let t = trackPorts(null, [page(3000), page(8000)], T);
	t = trackPorts(t, [page(8000)], T + 1000);
	assert.deepEqual(shown(t), [
		[3000, "closed"],
		[8000, "open"],
	]);
	assert.deepEqual(shown(trackPorts(t, [page(8000)], T + 5999)), [
		[3000, "closed"],
		[8000, "open"],
	]);
	assert.deepEqual(shown(trackPorts(t, [page(8000)], T + 6000)), [[8000, "open"]]);
});

test("a port that reopens while still listed as closed is new again", () => {
	let t = trackPorts(null, [page(3000)], T);
	t = trackPorts(t, [], T + 1000);
	assert.deepEqual(shown(trackPorts(t, [page(3000)], T + 2000)), [[3000, "new"]]);
});

test("what opened since the last look is said in one sentence, with the page's title", () => {
	const first = trackPorts(null, [page(3000)], T);
	assert.equal(portNews(first, T), null);
	assert.equal(portNews(trackPorts(first, [page(3000), page(5173, "Vite App")], T + 1000), T + 1000), "Port 5173 opened: Vite App");
	assert.equal(portNews(trackPorts(first, [page(3000), page(5173), page(6006)], T + 1000), T + 1000), "Ports 5173 and 6006 opened");
	const later = trackPorts(trackPorts(first, [page(3000), page(5173)], T + 1000), [page(3000), page(5173)], T + 2000);
	assert.equal(portNews(later, T + 2000), null);
});

test("the list next changes when a new mark expires or a closed port drops, whichever is first", () => {
	let t = trackPorts(null, [page(3000), page(8000)], T);
	assert.equal(nextPortChange(t, T), null);
	t = trackPorts(t, [page(3000), page(5173)], T + 1000);
	assert.equal(nextPortChange(t, T + 1000), CLOSED_MS);
	assert.equal(nextPortChange(trackPorts(t, [page(3000), page(5173)], T + 7000), T + 7000), NEW_MS - 6000);
});

const LAN = { lan: true, machine: "machine-a" };
const DOMAIN = { lan: false, machine: "machine-a" };

test("a server that did not answer is blamed on the sandbox, never on the network", () => {
	const text = portFailure(3000, "nothing answered on port 3000 in the sandbox", LAN);
	assert.equal(text, "Port 3000 did not open: nothing answered in the sandbox. The server in the sandbox stopped or has not started yet.");
	assert.doesNotMatch(text, /network|tailnet/);
	assert.match(portFailure(3000, "connection refused", DOMAIN), /stopped or has not started yet\.$/);
});

test("a machine that cannot be reached gets the network advice only without a preview domain", () => {
	assert.equal(portFailure(3000, "could not reach machine-a", LAN), "Port 3000 did not open: could not reach machine-a. Join machine-a's network or tailnet and tap again.");
	assert.equal(portFailure(3000, "the request timed out", DOMAIN), "Port 3000 did not open: the request timed out. Check this device's connection and tap again.");
});

test("any other failure says what went wrong and to tap again", () => {
	assert.equal(portFailure(8000, "the browser blocked the new tab. Allow pop-ups for this app", LAN), "Port 8000 did not open: the browser blocked the new tab. Allow pop-ups for this app. Tap again to retry.");
});
