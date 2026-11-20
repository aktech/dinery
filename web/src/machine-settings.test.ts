import { test } from "node:test";
import assert from "node:assert/strict";
import { formOf, networksProblem, settingsOf, summary } from "./machine-settings.ts";

test("blank fields are unset and hosts split on commas and spaces", () => {
	assert.deepEqual(settingsOf({ piModels: "  ", piDefaultModel: " ", lanHosts: " a.example.com,b.example.com\n 10.0.0.5 ,, ", growMaxGb: "", stallMinutes: "", sandboxCpus: "", sandboxMemoryGb: "", networks: "" }), {
		lan_hosts: ["a.example.com", "b.example.com", "10.0.0.5"],
	});
	assert.deepEqual(settingsOf({ piModels: '{"providers":{}}', piDefaultModel: " lab/gpu ", lanHosts: "", growMaxGb: "", stallMinutes: "", sandboxCpus: "", sandboxMemoryGb: "", networks: "" }), {
		lan_hosts: [],
		pi_models: '{"providers":{}}',
		pi_default_model: "lab/gpu",
	});
});

test("a machine's settings survive a round trip through the form", () => {
	const s = { pi_models: '{"providers":{}}', pi_default_model: "lab/gpu", lan_hosts: ["a.example.com", "10.0.0.5"] };
	assert.deepEqual(settingsOf(formOf(s)), s);
	assert.deepEqual(settingsOf(formOf({ lan_hosts: [] })), { lan_hosts: [] });
});

test("the row says where Pi starts, Claude when nothing is set", () => {
	assert.equal(summary({ lan_hosts: [] }), "Pi starts on anthropic/claude-opus-5-5, no LAN hosts");
	assert.equal(summary({ pi_default_model: "lab/gpu", lan_hosts: ["a.example.com"] }), "Pi starts on lab/gpu, 1 LAN host");
});

test("the auto-grow ceiling is typed in GB and the stall window in minutes; blank is unset", () => {
	const base = { piModels: "", piDefaultModel: "", lanHosts: "", sandboxCpus: "", sandboxMemoryGb: "", networks: "" };
	assert.deepEqual(settingsOf({ ...base, growMaxGb: " 8 ", stallMinutes: "15" }), { lan_hosts: [], memory_grow_max_mib: 8192, stall_minutes: 15 });
	assert.deepEqual(settingsOf({ ...base, growMaxGb: "1.5", stallMinutes: " " }), { lan_hosts: [], memory_grow_max_mib: 1536 });
	const s = { lan_hosts: [], memory_grow_max_mib: 8192, stall_minutes: 20 };
	assert.deepEqual(settingsOf(formOf(s)), s);
	assert.equal(summary(s), "Pi starts on anthropic/claude-opus-5-5, no LAN hosts, grows to 8 GB after running out of memory");
});

test("private networks are one per line, name:kind:ranges, and the row names them", () => {
	const base = { piModels: "", piDefaultModel: "", lanHosts: "", growMaxGb: "", stallMinutes: "", sandboxCpus: "", sandboxMemoryGb: "" };
	const s = settingsOf({ ...base, networks: " wg-ops:wireguard:10.20.0.0/24, fd00::/8 \n\n lab:wireguard:10.30.0.0/16" });
	assert.deepEqual(s, {
		lan_hosts: [],
		networks: [
			{ name: "wg-ops", kind: "wireguard", cidrs: ["10.20.0.0/24", "fd00::/8"] },
			{ name: "lab", kind: "wireguard", cidrs: ["10.30.0.0/16"] },
		],
	});
	assert.deepEqual(settingsOf(formOf(s)), s);
	assert.equal(summary(s), "Pi starts on anthropic/claude-opus-5-5, no LAN hosts, on networks wg-ops and lab");
	// A line that is not name:kind:ranges is named before anything is sent; the machine checks the rest.
	assert.equal(networksProblem("wg-ops:wireguard:10.20.0.0/24\nwg-ops"), 'Line 2, "wg-ops", is not a network: write name:wireguard:ranges, for example wg-ops:wireguard:10.20.0.0/24');
	assert.equal(networksProblem("x:ipsec:10.0.0.0/8"), 'Line 1, "x:ipsec:10.0.0.0/8", is not a network: write name:wireguard:ranges, for example wg-ops:wireguard:10.20.0.0/24');
	assert.equal(networksProblem(" wg-ops:WireGuard:10.20.0.0/24 \n"), null);
});

test("a new sandbox's size is typed in CPUs and GB, blank is the machine's share, and the row says it", () => {
	const base = { piModels: "", piDefaultModel: "", lanHosts: "", growMaxGb: "", stallMinutes: "", networks: "" };
	assert.deepEqual(settingsOf({ ...base, sandboxCpus: " 12 ", sandboxMemoryGb: "16" }), { lan_hosts: [], sandbox_cpus: 12, sandbox_memory_mib: 16384 });
	assert.deepEqual(settingsOf({ ...base, sandboxCpus: "", sandboxMemoryGb: " " }), { lan_hosts: [] });
	const s = { lan_hosts: [], sandbox_cpus: 12, sandbox_memory_mib: 16384 };
	assert.deepEqual(settingsOf(formOf(s)), s);
	assert.equal(summary(s), "Pi starts on anthropic/claude-opus-5-5, no LAN hosts, new sandboxes get 12 CPUs and 16 GB");
	assert.equal(summary({ lan_hosts: [], sandbox_cpus: 8 }), "Pi starts on anthropic/claude-opus-5-5, no LAN hosts, new sandboxes get 8 CPUs");
});
