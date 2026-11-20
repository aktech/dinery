// The fleet relay (`dine relay set`): once a fleet has its own relay, this
// browser dials every machine through it, so it finds a machine that has
// moved even before the machine's new address reaches it.

import type { MachineInfo } from "./types";

/** The machine as it is dialed: through the fleet relay when there is one. */
export function dialed(m: MachineInfo, fleetRelay: string | null): MachineInfo {
	return fleetRelay ? { ...m, relay: fleetRelay } : m;
}

/** The fleet relay: config.json's when it names one, else the one this browser saved. */
export function fleetRelayFrom(config: unknown, saved: string | null): string | null {
	const named = (config as { relay?: unknown } | null)?.relay;
	return httpsUrl(named) ?? httpsUrl(saved);
}

/** `v` when it is an https URL, which is all a browser can reach a relay on. */
export function httpsUrl(v: unknown): string | null {
	if (typeof v !== "string") return null;
	try {
		return new URL(v).protocol === "https:" ? v : null;
	} catch {
		return null;
	}
}
