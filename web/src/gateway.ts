// Requests only the machine at the other end of the app's WebSocket answers
// (pack links, a terminal's request to send work here): they are never
// forwarded, so they go out with no `?machine=`, which over the WebSocket is
// a machine whose id is "" (ws-transport.ts). Over iroh there is no gateway.

import type { Dine } from "./dine";
import type { Request, Response } from "./types";

/** Asks the gateway machine and returns its answer when it is `want`; throws its error otherwise. */
export async function askGateway<R extends Response["result"]>(dine: Dine, req: Request, want: R): Promise<Extract<Response, { result: R }>> {
	if (!dine.gateway) throw new Error("this needs the app reached through its website");
	const r = await dine.request({ id: "", name: dine.gateway, relay: "" }, req);
	if (r.result === want) return r as Extract<Response, { result: R }>;
	throw new Error(r.result === "error" ? r.message : `unexpected reply ${r.result}`);
}
