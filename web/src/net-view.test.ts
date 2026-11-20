import { test } from "node:test";
import assert from "node:assert/strict";
import { filterFleet, fleetBlocked, fleetCsv, fleetNotes, fleetRows, fleetTotals, groupFleet, hostRows, matchHost, netLine, netRows, netSummary, rowCalls, sortFleet, type FleetRow } from "./net-view.ts";
import type { NetPart, NetRecord, NetSummaryRow } from "./types.ts";

const at = (ms: number, ev: Record<string, unknown>) => ({ at_ms: ms, sandbox: "ws-1", owner: "owner", ...ev }) as NetRecord;
const conn = (ms: number, over: Record<string, unknown> = {}) => at(ms, { kind: "conn", id: 1, phase: "close", proto: "tcp", dst_ip: "140.82.112.3", dst_port: 443, host: "github.com", up: 2048, down: 3 * 1048576, start_ms: 0, dur_ms: 2300, ...over });
const part = (records: NetRecord[], over: Partial<NetPart> = {}): NetPart => ({ machine: "machine-a", records, more: false, rows: [], lost: 0, ...over });

test("an HTTP request reads as method, path, status and the credential by name", () => {
	const r = at(0, { kind: "http", conn: 0, host: "api.github.com", dst_ip: "140.82.112.6", dst_port: 443, method: "GET", path: "/repos/a/b?page=*", status: 200, up: 0, down: 0, dur_ms: 80, credential: "github-token", via: "egress" });
	assert.deepEqual(netLine(r), { kind: "HTTP", host: "api.github.com", dest: "140.82.112.6:443", detail: "GET /repos/a/b?page=* 200 · github-token", blocked: false });
});

test("a request without an answer or a credential says so plainly", () => {
	const r = at(0, { kind: "http", conn: 0, host: "s3.amazonaws.com", dst_ip: "", dst_port: 0, method: "PUT", path: "/b/k", up: 0, down: 0, dur_ms: 0, via: "aws" });
	assert.deepEqual(netLine(r), { kind: "HTTP", host: "s3.amazonaws.com", dest: "", detail: "PUT /b/k, no answer", blocked: false });
});

test("a closed connection shows bytes each way and how long it lasted; an open one is not shown", () => {
	assert.deepEqual(netLine(conn(0)), { kind: "TCP", host: "github.com", dest: "140.82.112.3:443", detail: "2.0 KiB up, 3.0 MiB down, 2.3 s", blocked: false });
	assert.equal(netLine(conn(0, { phase: "open" })), null);
	assert.equal(netLine(conn(0, { proto: "udp", host: undefined, dst_ip: "2001:db8::1", dst_port: 3478, up: 10, down: 0, dur_ms: 90, error: "connection reset" }))?.dest, "[2001:db8::1]:3478");
	assert.equal(netLine(conn(0, { up: 10, down: 0, dur_ms: 90, error: "connection reset" }))?.detail, "10 B up, 0 B down, 90 ms, connection reset");
	assert.equal(netLine(conn(0, { dur_ms: 125_000 }))?.detail, "2.0 KiB up, 3.0 MiB down, 2 min 5 s");
});

test("a DNS question shows its type, answer code and answers", () => {
	assert.deepEqual(netLine(at(0, { kind: "dns", qname: "github.com", qtype: "A", rcode: "NOERROR", answers: ["140.82.112.3", "140.82.112.4"], dur_ms: 4 })), { kind: "DNS", host: "github.com", dest: "", detail: "A NOERROR 140.82.112.3, 140.82.112.4", blocked: false });
	assert.equal(netLine(at(0, { kind: "dns", qname: "nope.example", qtype: "AAAA", rcode: "NXDOMAIN", answers: [], dur_ms: 4 }))?.detail, "AAAA NXDOMAIN");
});

test("a refusal shows what was refused, why, and what refused it", () => {
	const r = at(0, { kind: "blocked", host: "evil.example", dst_ip: "203.0.113.9", dst_port: 443, method: "POST", path: "/upload", reason: "not on the allowlist", by: "egress" });
	assert.deepEqual(netLine(r), { kind: "Blocked", host: "evil.example", dest: "203.0.113.9:443", detail: "POST /upload: not on the allowlist, refused by egress", blocked: true });
	assert.equal(netLine(at(0, { kind: "blocked", reason: "ping is not allowed", by: "msb" }))?.detail, "ping is not allowed, refused by msb");
});

test("records about the log itself are not calls", () => {
	assert.equal(netLine(at(0, { kind: "loss", dropped: 3 })), null);
	assert.equal(netLine(at(0, { kind: "open", writer: "egress-1", anchors: [] })), null);
	assert.equal(netLine(at(0, { kind: "pruned", files: [] })), null);
});

test("rows come newest first across machines, meta records and opens left out", () => {
	const rows = netRows([part([conn(1000), conn(3000, { phase: "open" }), at(4000, { kind: "loss", dropped: 1 })]), part([conn(2000, { host: "pypi.org" })])]);
	assert.deepEqual(rows.map((r) => [r.at_ms, r.line.host]), [[2000, "pypi.org"], [1000, "github.com"]]);
});

test("the summary counts the last hour's calls and hosts, refusals and lost records", () => {
	const now = 10 * 3_600_000;
	const parts = [
		part(
			[
				conn(now - 2 * 3_600_000, { host: "old.example" }),
				conn(now - 60_000),
				conn(now - 30_000, { host: "GitHub.com" }),
				at(now - 20_000, { kind: "blocked", host: "evil.example", reason: "r", by: "egress" }),
				at(now - 10_000, { kind: "dns", qname: "pypi.org", qtype: "A", rcode: "NOERROR", answers: [], dur_ms: 1 }),
			],
			{ lost: 4 },
		),
	];
	assert.deepEqual(netSummary(parts, now), { calls: "4 calls to 3 hosts in the last hour", blocked: "1 blocked", lost: "4 records could not be written" });
	assert.deepEqual(netSummary([part([conn(now - 1000)])], now), { calls: "1 call to 1 host in the last hour" });
	assert.deepEqual(netSummary([part([], { lost: 1 })], now), { calls: "No calls in the last hour", lost: "1 record could not be written" });
});

test("by host adds every hour's counts up per host, busiest first, credentials once each", () => {
	const row = (hour: number, host: string, over: Partial<NetSummaryRow> = {}): NetSummaryRow => ({ hour_ms: hour, sandbox: "ws-1", owner: "owner", host, requests: 0, conns: 0, dns: 0, blocked: 0, up: 0, down: 0, ...over });
	const rows = hostRows([
		part([], { rows: [row(2, "api.github.com", { requests: 3, up: 100, down: 924, credentials: ["github-token"] }), row(2, "pypi.org", { conns: 1, dns: 1 })] }),
		part([], { rows: [row(1, "api.github.com", { requests: 2, blocked: 1, credentials: ["github-token", "gh-2"] })] }),
	]);
	assert.deepEqual(rows, [
		{ host: "api.github.com", requests: 5, conns: 0, dns: 0, blocked: 1, bytes: "1.0 KiB", credentials: "github-token, gh-2" },
		{ host: "pypi.org", requests: 0, conns: 1, dns: 1, blocked: 0, bytes: "0 B", credentials: "" },
	]);
});

const sum = (hour: number, sandbox: string, host: string, over: Partial<NetSummaryRow> = {}): NetSummaryRow => ({ hour_ms: hour, sandbox, owner: "owner", host, requests: 0, conns: 0, dns: 0, blocked: 0, up: 0, down: 0, ...over });

test("the fleet table adds up each machine's sandbox and host over the hours, busiest first", () => {
	const rows = fleetRows([
		part([], { machine: "workstation", rows: [sum(1, "ws-1", "api.github.com", { requests: 2, up: 100, down: 2000, credentials: ["github"] }), sum(2, "ws-1", "api.github.com", { requests: 3, blocked: 1, up: 24, down: 48, credentials: ["github", "gh-2"] }), sum(2, "ws-2", "pypi.org", { conns: 1 })] }),
		part([], { machine: "studio", rows: [sum(2, "ws-1", "api.github.com", { requests: 9 }), sum(2, "ws-9", "pypi.org", { conns: 1 })] }),
	]);
	assert.deepEqual(rows, [
		{ machine: "studio", sandbox: "ws-1", host: "api.github.com", requests: 9, conns: 0, dns: 0, blocked: 0, up: 0, down: 0, credentials: [] },
		{ machine: "workstation", sandbox: "ws-1", host: "api.github.com", requests: 5, conns: 0, dns: 0, blocked: 1, up: 124, down: 2048, credentials: ["github", "gh-2"] },
		{ machine: "studio", sandbox: "ws-9", host: "pypi.org", requests: 0, conns: 1, dns: 0, blocked: 0, up: 0, down: 0, credentials: [] },
		{ machine: "workstation", sandbox: "ws-2", host: "pypi.org", requests: 0, conns: 1, dns: 0, blocked: 0, up: 0, down: 0, credentials: [] },
	]);
});

const row = (machine: string, sandbox: string, host: string, over: Partial<FleetRow> = {}): FleetRow => ({ machine, sandbox, host, requests: 0, conns: 0, dns: 0, blocked: 0, up: 0, down: 0, credentials: [], ...over });
const table = [
	row("workstation", "ws-1", "api.github.com", { requests: 5, blocked: 1, up: 124, down: 2048, credentials: ["github"] }),
	row("studio", "ws-9", "pypi.org", { conns: 3, down: 900_000 }),
	row("workstation", "ws-2", "pypi.org", { conns: 1, dns: 2, down: 10 }),
	row("studio", "ws-9", "evil.example", { blocked: 4 }),
];

test("the table filter matches host, sandbox, machine or credential, and narrows by machine, credential use and refusals", () => {
	const hosts = (rs: FleetRow[]) => rs.map((r) => `${r.machine}/${r.host}`);
	assert.deepEqual(hosts(filterFleet(table, { q: "PYPI" })), ["studio/pypi.org", "workstation/pypi.org"]);
	assert.deepEqual(hosts(filterFleet(table, { q: "github" })), ["workstation/api.github.com"]);
	assert.deepEqual(hosts(filterFleet(table, { q: "ws-9" })), ["studio/pypi.org", "studio/evil.example"]);
	// The sandbox's repository and agent come from the app; they match as well.
	assert.deepEqual(hosts(filterFleet(table, { q: "billing" }, (r) => (r.sandbox === "ws-2" ? "billing api" : ""))), ["workstation/pypi.org"]);
	assert.deepEqual(hosts(filterFleet(table, { machines: ["studio"] })), ["studio/pypi.org", "studio/evil.example"]);
	assert.deepEqual(hosts(filterFleet(table, { creds: "with" })), ["workstation/api.github.com"]);
	assert.equal(filterFleet(table, { creds: "without" }).length, 3);
	assert.deepEqual(hosts(filterFleet(table, { blocked: true })), ["workstation/api.github.com", "studio/evil.example"]);
	assert.equal(filterFleet(table, {}).length, 4);
});

test("a column sorts its numbers as numbers and its words as words, either way, ties busiest first", () => {
	const order = (rs: FleetRow[]) => rs.map((r) => `${r.sandbox}/${r.host}`);
	assert.deepEqual(order(sortFleet(table, "down", "desc")), ["ws-9/pypi.org", "ws-1/api.github.com", "ws-2/pypi.org", "ws-9/evil.example"]);
	assert.deepEqual(order(sortFleet(table, "down", "asc")), ["ws-9/evil.example", "ws-2/pypi.org", "ws-1/api.github.com", "ws-9/pypi.org"]);
	assert.deepEqual(order(sortFleet(table, "host", "asc")), ["ws-1/api.github.com", "ws-9/evil.example", "ws-9/pypi.org", "ws-2/pypi.org"]);
	assert.deepEqual(order(sortFleet(table, "blocked", "desc")).slice(0, 2), ["ws-9/evil.example", "ws-1/api.github.com"]);
	// The input is left as it was.
	assert.equal(table[0].host, "api.github.com");
});

test("grouping by host or by sandbox adds the counts up, busiest first, and says how many sandboxes or hosts each covers", () => {
	const byHost = groupFleet(table, "host");
	assert.deepEqual(
		byHost.map((g) => [g.host, g.conns, g.dns, g.down, g.sandboxes, g.machine]),
		[
			["api.github.com", 0, 0, 2048, 1, "workstation"],
			["pypi.org", 4, 2, 900_010, 2, ""],
			["evil.example", 0, 0, 0, 1, "studio"],
		],
	);
	const bySandbox = groupFleet(table, "sandbox");
	assert.deepEqual(
		bySandbox.map((g) => [g.machine, g.sandbox, g.blocked, g.hosts, g.host]),
		[
			["studio", "ws-9", 4, 2, ""],
			["workstation", "ws-1", 1, 1, "api.github.com"],
			["workstation", "ws-2", 0, 1, "pypi.org"],
		],
	);
	assert.equal(groupFleet(table, "pair").length, 4);
});

test("the totals add every count and byte of the rows shown", () => {
	assert.deepEqual(fleetTotals(table), { requests: 5, conns: 4, dns: 2, blocked: 5, up: 124, down: 902_058, sandboxes: 3, hosts: 3 });
});

test("the CSV has a header and one line per row, quoting what needs it", () => {
	const csv = fleetCsv([row("machine-a", "ws-1", 'we"ird,host', { requests: 2, up: 10, credentials: ["a", "b"] })], (r) => `repo ${r.sandbox}`);
	assert.equal(csv, 'machine,sandbox,host,requests,connections,dns,blocked,bytes_up,bytes_down,credentials\nmachine-a,repo ws-1,"we""ird,host",2,0,0,0,10,0,a b\n');
});

test("the host filter matches part of a name, in any case, and an empty filter keeps everything", () => {
	const rows = [{ host: "api.github.com" }, { host: "github.com" }, { host: "pypi.org" }, { host: "" }];
	assert.deepEqual(matchHost(rows, "API.GitHub").map((r) => r.host), ["api.github.com"]);
	assert.deepEqual(matchHost(rows, " github.com ").map((r) => r.host), ["api.github.com", "github.com"]);
	assert.equal(matchHost(rows, "  ").length, 4);
});

test("refusals across the fleet come newest first with the machine, sandbox and reason", () => {
	const blocked = (ms: number, sandbox: string, host: string) => ({ ...at(ms, { kind: "blocked", host, dst_ip: "203.0.113.9", dst_port: 443, reason: "not on the allowlist", by: "egress" }), sandbox }) as NetRecord;
	const out = fleetBlocked([part([blocked(1000, "ws-1", "evil.example"), conn(5000)], { machine: "workstation" }), part([blocked(3000, "ws-7", "paste.example")], { machine: "studio" })]);
	assert.deepEqual(out, [
		{ at_ms: 3000, machine: "studio", sandbox: "ws-7", host: "paste.example", dest: "203.0.113.9:443", detail: "not on the allowlist, refused by egress" },
		{ at_ms: 1000, machine: "workstation", sandbox: "ws-1", host: "evil.example", dest: "203.0.113.9:443", detail: "not on the allowlist, refused by egress" },
	]);
});

test("a machine that did not answer is named, and lost records are counted per machine", () => {
	assert.deepEqual(fleetNotes([part([], { machine: "workstation", lost: 1 }), part([], { machine: "studio", error: "connection refused" }), part([], { machine: "rack", lost: 12 }), part([], { machine: "laptop" })]), [
		{ machine: "studio", text: "studio did not answer: connection refused" },
		{ machine: "workstation", text: "workstation: 1 record could not be written" },
		{ machine: "rack", text: "rack: 12 records could not be written" },
	]);
});

test("a row's calls are the records of its sandbox and host, newest first, with when they started and stopped", () => {
	const rec = (at_ms: number, sandbox: string, ev: Record<string, unknown>) => ({ at_ms, sandbox, owner: "o", ...ev }) as NetRecord;
	const http = (host: string) => ({ kind: "http", conn: 1, host, dst_ip: "10.0.0.1", dst_port: 443, method: "GET", path: "/", status: 200, up: 1, down: 2, dur_ms: 3, via: "egress" });
	const parts: NetPart[] = [
		{ machine: "rack", more: false, rows: [], lost: 0, records: [rec(100, "web", http("API.github.com")), rec(300, "web", http("api.github.com")), rec(200, "web", http("pypi.org")), rec(250, "api", http("api.github.com")), rec(150, "web", { kind: "dns", qname: "api.github.com", qtype: "A", rcode: "NOERROR", answers: [], dur_ms: 1 })] },
	];
	const one = rowCalls(parts, { sandbox: "web", host: "api.github.com" });
	assert.deepEqual(one.calls.map((c) => c.at_ms), [300, 150, 100]);
	assert.deepEqual([one.first_ms, one.last_ms], [100, 300]);
	// A row grouped by host spans every sandbox; one grouped by sandbox spans every host.
	assert.deepEqual(rowCalls(parts, { sandbox: "", host: "api.github.com" }).calls.map((c) => c.at_ms), [300, 250, 150, 100]);
	assert.equal(rowCalls(parts, { sandbox: "web", host: "" }).calls.length, 4);
	assert.deepEqual(rowCalls([], { sandbox: "web", host: "x" }), { calls: [], first_ms: null, last_ms: null });
});
