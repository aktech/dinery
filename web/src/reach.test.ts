import { test } from "node:test";
import assert from "node:assert/strict";
import { reachBlocker, reachProblem } from "./reach.ts";

const atlas = { id: "m-atlas", name: "Atlas", lan: ["wiki.example.com"], networks: [] };
const pico = { id: "m-pico", name: "Pico", lan: [], networks: [] };
// A token connector the owner added on one machine: the app knows it by its host in that machine's LAN hosts.
const wiki = { name: "wiki", env: "WIKI_TOKEN", hosts: ["wiki.example.com"], connection: { provider: "wiki" } };
const github = { name: "github", env: "GH_TOKEN", hosts: ["github.com"] };

test("a credential on one machine's home network is named, with the machine that reaches it", () => {
	assert.deepEqual(reachProblem([github, wiki], "m-pico", [atlas, pico]), { text: "wiki is reachable only from Atlas.", machines: ["m-atlas"] });
	assert.equal(reachProblem([github, wiki], "m-atlas", [atlas, pico]), null);
	assert.equal(reachProblem([github], "m-pico", [atlas, pico]), null);
});

test("any LAN host counts, by the credential's name; a machine not yet heard from blocks nothing", () => {
	const llm = { name: "llm", env: "LLM_KEY", hosts: ["llm.home.example"] };
	const home = { id: "m-home", name: "Home", lan: ["llm.home.example"], networks: [] };
	assert.deepEqual(reachProblem([llm], "m-pico", [home, pico]), { text: "llm is reachable only from Home.", machines: ["m-home"] });
	assert.equal(reachProblem([llm], "m-pico", [home, { ...pico, lan: null, networks: null }]), null);
});

test("for any machine, the problem is the one a machine that cannot reach them would have", async () => {
	const { reachFor } = await import("./reach.ts");
	assert.deepEqual(reachFor([wiki], "any", [atlas, pico]), { text: "wiki is reachable only from Atlas.", machines: ["m-atlas"] });
	assert.equal(reachFor([wiki], "any", [atlas]), null);
	assert.equal(reachFor([wiki], "m-atlas", [atlas, pico]), null);
});

const warehouse = { name: "warehouse", env: "PGPASSWORD", hosts: [], db: { network: "lab" } };
const lab = (id: string, name: string) => ({ id, name, lan: [], networks: ["lab"] });

test("a database credential names the machines on its network, and none elsewhere block it", () => {
	assert.deepEqual(reachProblem([github, warehouse], "m-pico", [lab("m-atlas", "Atlas"), pico]), { text: "warehouse lives on network lab, which only Atlas is on.", machines: ["m-atlas"] });
	assert.equal(reachProblem([warehouse], "m-atlas", [lab("m-atlas", "Atlas"), pico]), null);
	assert.deepEqual(reachProblem([warehouse], "m-pico", [lab("m-atlas", "Atlas"), lab("m-studio", "Studio"), pico]).machines, ["m-atlas", "m-studio"]);
	assert.equal(reachProblem([warehouse], "m-pico", [lab("m-atlas", "Atlas"), { ...pico, lan: null, networks: null }]), null);
});

test("a database on a network no machine is on says how to fix it", () => {
	assert.deepEqual(reachProblem([warehouse], "m-pico", [pico]), {
		text: "warehouse lives on network lab. No machine of the fleet is on network lab: join one and add it in Settings > Machines.",
		machines: [],
	});
});

test("for any machine, a database off one machine's network is named with the machines on it", async () => {
	const { reachFor } = await import("./reach.ts");
	assert.deepEqual(reachFor([warehouse], "any", [lab("m-atlas", "Atlas"), pico]), { text: "warehouse lives on network lab, which only Atlas is on.", machines: ["m-atlas"] });
	assert.equal(reachFor([warehouse], "any", [lab("m-atlas", "Atlas")]), null);
});

test("Start says to move only when some machine would work", () => {
	assert.equal(reachBlocker(reachProblem([warehouse], "m-pico", [lab("m-atlas", "Atlas"), pico])), "warehouse lives on network lab, which only Atlas is on. Start it there, or leave it out.");
	assert.equal(reachBlocker(reachProblem([warehouse], "m-pico", [pico])), "warehouse lives on network lab. No machine of the fleet is on network lab: join one and add it in Settings > Machines. Or leave it out.");
	assert.equal(reachBlocker(null), null);
});
