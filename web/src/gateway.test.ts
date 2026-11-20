import { test } from "node:test";
import assert from "node:assert/strict";
import { askGateway } from "./gateway.ts";
import type { Dine } from "./dine";
import type { MachineInfo, Request, Response } from "./types.ts";

const fake = (gateway: string | null, answer: Response) => {
	const sent: [MachineInfo, Request][] = [];
	const dine = { gateway, request: async (m: MachineInfo, req: Request) => (sent.push([m, req]), answer) } as unknown as Dine;
	return { dine, sent };
};

test("a gateway request goes to the machine with no id, which the WebSocket reaches without ?machine=", async () => {
	const { dine, sent } = fake("dine.example.org", { result: "pack_link", url: "https://dine.example.org/handoff/ABCD2345", expires_secs: 300 });
	const r = await askGateway(dine, { op: "pack_link", machine: "m2", workspace: "w1" }, "pack_link");
	assert.equal(r.url, "https://dine.example.org/handoff/ABCD2345");
	assert.deepEqual(sent[0][0], { id: "", name: "dine.example.org", relay: "" });
});

test("the gateway's error, or another reply, is thrown; over iroh nothing is sent", async () => {
	await assert.rejects(askGateway(fake("dine.example.org", { result: "error", message: "no terminal waits with that code" }).dine, { op: "device_lookup", user_code: "WXYZ-2345" }, "device_request"), /no terminal waits/);
	await assert.rejects(askGateway(fake("dine.example.org", { result: "ok" }).dine, { op: "device_lookup", user_code: "WXYZ-2345" }, "device_request"), /unexpected reply ok/);
	const iroh = fake(null, { result: "ok" });
	await assert.rejects(askGateway(iroh.dine, { op: "device_decide", user_code: "WXYZ-2345", approve: true }, "ok"));
	assert.equal(iroh.sent.length, 0);
});
