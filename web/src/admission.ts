// A device joins the fleet when the owner adds its key on the machine
// (`dine device add <key>`). Nothing tells the device so; the app asks the
// machine until it answers.

import type { MachineInfo } from "./types";

/** The machine to be added to: the first of config.json, or null when it names none. */
export function signInMachine(config: unknown): MachineInfo | null {
	return configMachines(config)[0] ?? null;
}

/** Every well-formed machine config.json names, in its order. */
export function configMachines(config: unknown): MachineInfo[] {
	const c = config as { machines?: unknown } | null;
	const list = Array.isArray(c?.machines) ? (c.machines as Partial<MachineInfo>[]) : [];
	return list.flatMap((m) => (typeof m?.id === "string" && typeof m.name === "string" && typeof m.relay === "string" ? [{ id: m.id, name: m.name, relay: m.relay }] : []));
}

/**
 * Calls `admitted` every `everyMs` until it returns true, and resolves true.
 * A try that fails counts as not admitted yet. Resolves false once `stop`
 * is aborted.
 */
export async function waitForAdmission(admitted: () => Promise<boolean>, everyMs: number, stop: AbortSignal): Promise<boolean> {
	while (!stop.aborted) {
		if (await admitted().catch(() => false)) return !stop.aborted;
		if (stop.aborted) break;
		await new Promise<void>((resolve) => {
			const t = setTimeout(done, everyMs);
			stop.addEventListener("abort", done, { once: true });
			function done() {
				clearTimeout(t);
				stop.removeEventListener("abort", done);
				resolve();
			}
		});
	}
	return false;
}
