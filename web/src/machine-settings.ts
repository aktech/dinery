import type { MachineNetwork, MachineSettings } from "./types";

/** The machine settings form's fields, as text. */
export type MachineForm = { piModels: string; piDefaultModel: string; lanHosts: string; growMaxGb: string; stallMinutes: string; sandboxCpus: string; sandboxMemoryGb: string; networks: string };

/** Pi's model when a machine names none (presets::PI_FALLBACK_MODEL). */
export const PI_FALLBACK_MODEL = "anthropic/claude-opus-5-5";

export function formOf(s: MachineSettings): MachineForm {
	return {
		piModels: s.pi_models ?? "",
		piDefaultModel: s.pi_default_model ?? "",
		lanHosts: s.lan_hosts.join(", "),
		growMaxGb: s.memory_grow_max_mib ? String(s.memory_grow_max_mib / 1024) : "",
		stallMinutes: s.stall_minutes ? String(s.stall_minutes) : "",
		sandboxCpus: s.sandbox_cpus ? String(s.sandbox_cpus) : "",
		sandboxMemoryGb: s.sandbox_memory_mib ? String(s.sandbox_memory_mib / 1024) : "",
		networks: (s.networks ?? []).map((n) => `${n.name}:${n.kind}:${n.cidrs.join(", ")}`).join("\n"),
	};
}

/** Blank fields are unset; hosts are separated by commas or spaces. The machine checks the rest. */
export function settingsOf(f: MachineForm): MachineSettings {
	const s: MachineSettings = { lan_hosts: f.lanHosts.split(/[\s,]+/).filter(Boolean) };
	if (f.piModels.trim()) s.pi_models = f.piModels;
	if (f.piDefaultModel.trim()) s.pi_default_model = f.piDefaultModel.trim();
	// The machine refuses what is not a number or not in 128 MB steps, and says why.
	if (f.growMaxGb.trim()) s.memory_grow_max_mib = Math.round(Number(f.growMaxGb) * 1024);
	if (f.stallMinutes.trim()) s.stall_minutes = Number(f.stallMinutes);
	if (f.sandboxCpus.trim()) s.sandbox_cpus = Number(f.sandboxCpus);
	if (f.sandboxMemoryGb.trim()) s.sandbox_memory_mib = Math.round(Number(f.sandboxMemoryGb) * 1024);
	const networks = networkLines(f.networks).map(parseNetwork).filter((n): n is MachineNetwork => n !== null);
	if (networks.length) s.networks = networks;
	return s;
}

function networkLines(text: string): string[] {
	return text
		.split("\n")
		.map((l) => l.trim())
		.filter(Boolean);
}

/** `name:wireguard:range[, range]`, as `dine machine set --network` takes it. */
function parseNetwork(line: string): MachineNetwork | null {
	const m = /^([^:]+):(wireguard|wg):(.+)$/i.exec(line.trim());
	if (!m) return null;
	return { name: m[1].trim(), kind: "wireguard", cidrs: m[3].split(",").map((c) => c.trim()).filter(Boolean) };
}

/** Why the networks field cannot be sent, naming the line; null when every line reads. */
export function networksProblem(text: string): string | null {
	const lines = text.split("\n");
	for (let i = 0; i < lines.length; i++) {
		const l = lines[i].trim();
		if (l && !parseNetwork(l)) return `Line ${i + 1}, "${l}", is not a network: write name:wireguard:ranges, for example wg-ops:wireguard:10.20.0.0/24`;
	}
	return null;
}

/** One line for a machine's row: what its sandboxes get. */
export function summary(s: MachineSettings): string {
	const hosts = s.lan_hosts.length ? `${s.lan_hosts.length === 1 ? "1 LAN host" : `${s.lan_hosts.length} LAN hosts`}` : "no LAN hosts";
	const grow = s.memory_grow_max_mib ? `, grows to ${s.memory_grow_max_mib / 1024} GB after running out of memory` : "";
	const names = (s.networks ?? []).map((n) => n.name);
	const nets = names.length ? `, on ${names.length === 1 ? "network" : "networks"} ${names.length === 1 ? names[0] : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`}` : "";
	const parts = [s.sandbox_cpus ? `${s.sandbox_cpus} CPUs` : "", s.sandbox_memory_mib ? `${s.sandbox_memory_mib / 1024} GB` : ""].filter(Boolean);
	const size = parts.length ? `, new sandboxes get ${parts.join(" and ")}` : "";
	return `Pi starts on ${s.pi_default_model ?? PI_FALLBACK_MODEL}, ${hosts}${grow}${nets}${size}`;
}
