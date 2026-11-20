// Adding a device without a terminal (docs/pairing.md): the links a
// signed-in device shows as a QR code, and how a new device waits for
// approval (RFC 8628's answers).

/** A one-time code to join, and the machine that made it. */
export interface PairTarget {
	token: string;
	machine: string;
}

/** The link in a QR code: the iPhone app's own scheme, or this web app's `/pair` page. */
export function pairLink(kind: "app" | "web", origin: string, t: PairTarget): string {
	const frag = `#t=${t.token}&m=${t.machine}`;
	return kind === "app" ? `dinery://pair${frag}` : `${origin}/pair${frag}`;
}

const LOOPBACK = new Set(["127.0.0.1", "localhost", "[::1]"]);

/** A private (RFC 1918) or tailnet (100.64.0.0/10) IPv4 address, as `dine lan-app` serves on. */
function onLan(host: string): boolean {
	const o = host.split(".").map(Number);
	if (o.length !== 4 || o.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) return false;
	return o[0] === 10 || (o[0] === 172 && o[1] >= 16 && o[1] < 32) || (o[0] === 192 && o[1] === 168) || (o[0] === 100 && o[1] >= 64 && o[1] < 128);
}

/**
 * Where a browser's QR code points. A page on 127.0.0.1 is this machine's
 * own, which no phone can open: the link goes to the app the machine
 * serves on its LAN address (config.json's `lanApp`, `dine lan-app on`)
 * when there is one, and `phoneCanOpen` is false when there is not.
 */
export function pairOrigin(config: unknown, page: URL): { origin: string; phoneCanOpen: boolean } {
	if (!LOOPBACK.has(page.hostname)) return { origin: page.origin, phoneCanOpen: true };
	const value = (config as { lanApp?: unknown } | null)?.lanApp;
	try {
		const url = new URL(typeof value === "string" ? value : "");
		if (url.protocol === "http:" && onLan(url.hostname)) return { origin: url.origin, phoneCanOpen: true };
	} catch {
		// Not a URL: no LAN app.
	}
	return { origin: page.origin, phoneCanOpen: false };
}

/** The code and machine of a `/pair` page's address, or null when it is not one. */
export function readPairLink(pathname: string, hash: string): PairTarget | null {
	if (pathname !== "/pair") return null;
	const parts = hash.replace(/^#/, "").split("&");
	if (parts.length !== 2) return null;
	const kv = Object.fromEntries(parts.map((p) => p.split("=")));
	const token = kv.t as string | undefined;
	const machine = kv.m as string | undefined;
	if (!token || !/^[a-z2-7]{52}$/.test(token) || !machine || !/^[0-9a-f]{64}$/.test(machine)) return null;
	return { token, machine };
}

/** A device's code as it shows: BCDF-GHJK. */
export function showCode(code: string): string {
	return `${code.slice(0, 4)}-${code.slice(4)}`;
}

export type PairStep = { kind: "wait"; interval: number } | { kind: "admitted" } | { kind: "refused" } | { kind: "again" };

/** What a waiting device does after `pair_poll` answers `status`, asking every `interval` seconds. */
export function nextStep(status: string, interval: number): PairStep {
	switch (status) {
		case "authorization_pending":
			return { kind: "wait", interval };
		case "slow_down":
			return { kind: "wait", interval: interval + 5 };
		case "admitted":
			return { kind: "admitted" };
		case "access_denied":
			return { kind: "refused" };
		default:
			return { kind: "again" };
	}
}

/** `p`, or a failure saying so when the machine gives no answer within `ms` (the relay may refuse this device, or the machine be down). */
export function answerWithin<T>(p: Promise<T>, ms: number): Promise<T> {
	let t: ReturnType<typeof setTimeout> | undefined;
	const late = new Promise<never>((_, reject) => {
		t = setTimeout(() => reject(new Error(`no answer within ${ms / 1000} s`)), ms);
	});
	return Promise.race([p, late]).finally(() => clearTimeout(t));
}
