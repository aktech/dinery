// A workflow as New agent's starting values: every setting it saves, in the
// form's own fields, so the person can change any of them before Start. A
// start from here is a plain new agent; the saved workflow never changes.

import type { Fill } from "./new-agent";
import type { AgentDef } from "./types.ts";

export function workflowFill(d: AgentDef): Fill {
	const h = d.harness;
	const agent = h.kind === "preset" ? h.id : h.kind;
	return {
		prompt: d.prompt,
		...(h.kind === "command" ? { command: h.line } : {}),
		...(d.bare ? { profile: "bare" as const } : {}),
		workflow: { id: d.id, name: d.name, model: d.model ?? null, instructions: d.instructions, memory_mib: d.size?.memory_mib ?? null },
		proposed: {
			text: "",
			by: "",
			asked: null,
			dropped: [],
			repos: d.repos,
			agent,
			...(d.machine ? { machine: d.machine } : {}),
			credentials: d.credentials,
			network: d.network,
			delegate: d.delegate ? 1 : 0,
			browser_profiles: d.browser_profiles ?? [],
		},
	};
}
