// Connect Azure's words and choices: what the person is shown before a role
// is given, what an account says it may do, and what stays in Azure.
import { test } from "node:test";
import assert from "node:assert/strict";
import { SETUP_PERMISSIONS, accountLine, azureFlowFor, certCommand, chooseWhy, forgetAzureFlow, grantLine, rememberAzureFlow, scopeOf, scopeWords, stays } from "./azure-view.ts";
import type { AzureSubscription, CloudSpec } from "./types.ts";

const SUB = "5b000000-0000-4000-8000-000000000004";
const subs: AzureSubscription[] = [{ id: SUB, name: "Work", groups: ["agents", "prod"] }];

test("a scope is the subscription, or one of its resource groups", () => {
	assert.equal(scopeOf(SUB, null), `/subscriptions/${SUB}`);
	assert.equal(scopeOf(SUB, "agents"), `/subscriptions/${SUB}/resourceGroups/agents`);
	assert.equal(scopeWords(`/subscriptions/${SUB}`, subs), "the whole subscription Work");
	assert.equal(scopeWords(`/subscriptions/${SUB}/resourceGroups/agents`, subs), "resource group agents in Work");
	// Without the sign-in's list: the subscription's id, shortened.
	assert.equal(scopeWords(`/subscriptions/${SUB}/resourceGroups/agents`), "resource group agents in subscription 5b000000");
});

test("before agreeing, the person sees the app, the role, the scope and what agents get", () => {
	const line = grantLine({ label: "Fleet", client_id: "0c000000-0000-4000-8000-000000000002" }, "Reader", `/subscriptions/${SUB}/resourceGroups/agents`, subs, ["arm"]);
	assert.match(line, /Fleet/);
	assert.match(line, /0c000000-0000-4000-8000-000000000002/);
	assert.match(line, /role Reader/);
	assert.match(line, /resource group agents in Work/);
	assert.match(line, /Resource Manager/);
	const blobs = grantLine({ label: "Fleet", client_id: "x" }, "Storage Blob Data Reader", `/subscriptions/${SUB}`, subs, ["arm", "storage"]);
	assert.match(blobs, /Resource Manager and Storage/);
});

test("a choice is complete with a subscription and a role", () => {
	assert.equal(chooseWhy("", "reader", ""), "Pick a subscription");
	assert.equal(chooseWhy(SUB, "", ""), "Pick what agents may do");
	assert.equal(chooseWhy(SUB, "custom", " "), "Type the role's name or id");
	assert.equal(chooseWhy(SUB, "custom", "Website Contributor"), undefined);
	assert.equal(chooseWhy(SUB, "reader", ""), undefined);
});

const connected: CloudSpec = {
	provider: "azure",
	tenant_id: "0e000000-0000-4000-8000-000000000001",
	client_id: "0c000000-0000-4000-8000-000000000002",
	subscription_id: SUB,
	resources: ["https://management.azure.com"],
	connect: {
		app: "a1",
		principal_id: "05000000-0000-4000-8000-000000000003",
		assignments: [{ id: `/subscriptions/${SUB}/resourceGroups/agents/providers/Microsoft.Authorization/roleAssignments/r1`, scope: `/subscriptions/${SUB}/resourceGroups/agents`, role: "Reader" }],
		expires: 0,
	},
};

test("an account says the role it holds and where", () => {
	assert.equal(accountLine(connected), "Reader on resource group agents in subscription 5b000000");
	const none = { ...connected, connect: { ...connected.connect!, assignments: [] } };
	assert.equal(accountLine(none), "Holds a role it had before dine connected it");
});

test("disconnecting says what stays in Azure, with the commands that remove it", () => {
	const s = stays(connected);
	assert.match(s.text, /Enterprise applications/);
	assert.ok(s.commands.some((c) => c.includes("az role assignment delete --ids") && c.includes("roleAssignments/r1")));
	assert.ok(s.commands.some((c) => c === "az ad sp delete --id 0c000000-0000-4000-8000-000000000002"));
	assert.equal(certCommand("0c000000-0000-4000-8000-000000000002"), "az ad app credential reset --id 0c000000-0000-4000-8000-000000000002 --cert @dine-azure.pem --append");
});

test("a flow begun on a machine is found again there after Microsoft's sign-in, once", () => {
	const m = new Map<string, string>();
	const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
	rememberAzureFlow(store, "m1", "flow1");
	assert.equal(azureFlowFor(store, "m2"), null);
	assert.equal(azureFlowFor(store, "m1"), "flow1");
	forgetAzureFlow(store, "m1");
	assert.equal(azureFlowFor(store, "m1"), null);
});

test("set up asks for the least Graph permission first, the broader one only as the fallback", () => {
	assert.deepEqual(SETUP_PERMISSIONS.map((p) => p.key), ["create", "all"]);
	assert.equal(SETUP_PERMISSIONS[0].name, "AppRegistration.Create");
	assert.equal(SETUP_PERMISSIONS[1].name, "Application.ReadWrite.All");
	assert.ok(SETUP_PERMISSIONS.every((p) => p.detail.length > 20));
});
