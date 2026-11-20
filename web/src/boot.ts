// The steps of a sandbox's first boot, read from the detail dined reports
// while it is created: "booting the sandbox", "preparing web",
// "Installing Pi 1.5.2", "starting the agent".

/** An agent that installs inside the sandbox on first start. `seen`: dined has reported its install. */
export interface Install {
	name: string;
	seen: boolean;
}

export interface BootStep {
	key: string;
	label: string;
	phase: "done" | "now" | "todo";
}

const BUILD = "building the base image (first run only)";
const INSTALL = "Installing ";

const STEPS: [string, string][] = [
	["creating the sandbox", "Create the sandbox"],
	[BUILD, "Build the base image, first run only"],
	["booting the sandbox", "Boot the sandbox"],
	["preparing", "Prepare the code"],
	[INSTALL, "Install the agent"],
	["starting the agent", "Start the agent"],
];

/** The checklist for a sandbox being created. The base image and install steps show only when they apply. */
export function bootSteps(detail: string | null, state: string, install?: Install): BootStep[] {
	let current = state === "running" ? STEPS.length : Math.max(0, STEPS.findIndex(([key]) => detail?.startsWith(key)));
	const installing = STEPS[current]?.[0] === INSTALL;
	// dined says "starting the agent" just before it installs the agent, and again after.
	if (install && !install.seen && STEPS[current]?.[0] === "starting the agent") current -= 1;
	const out: BootStep[] = [];
	STEPS.forEach(([key, label], i) => {
		if (key === BUILD && current !== i) return;
		if (key === INSTALL && !install && !installing) return;
		if (i === current && detail && key === "preparing") label = `Prepare ${detail.replace(/^preparing /, "")}`;
		else if (i === current && installing) label = detail!.replace(/^Installing /, "Install ");
		else if (key === INSTALL && install) label = `Install ${install.name}`;
		out.push({ key, label, phase: i < current ? "done" : i === current ? "now" : "todo" });
	});
	return out;
}

/** How far the boot has come, from 0 to 1, for the stop that fills in as it boots. */
export function bootProgress(detail: string | null, state: string, install?: Install): number {
	if (state === "running") return 1;
	const steps = bootSteps(detail, state, install);
	return (steps.findIndex((s) => s.phase === "now") + 0.5) / steps.length;
}

/** What went wrong, as one sentence: dined's detail capitalized, ending in exactly one full stop. */
export function failureSentence(detail: string | null): string {
	const text = detail?.trim().replace(/[.\s]+$/, "");
	if (!text) return "It stopped while starting.";
	return text.charAt(0).toUpperCase() + text.slice(1) + ".";
}
