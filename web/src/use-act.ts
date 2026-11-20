// One action at a time on a machine, its failure shown in plain words.

import { useState } from "preact/hooks";
import { inPlainWords } from "./machine-error";
import type { MachineInfo } from "./types";
import { toast } from "./ui";

/** Whether an action is running, and `act`, which runs one and shows its failure as a toast in plain words. */
export function useAct(machine: MachineInfo): [boolean, (f: () => Promise<unknown>) => Promise<void>] {
	const [busy, setBusy] = useState(false);
	const act = async (f: () => Promise<unknown>) => {
		setBusy(true);
		try {
			await f();
		} catch (e) {
			toast(inPlainWords(e instanceof Error ? e.message : String(e), machine.name), "bad");
		} finally {
			setBusy(false);
		}
	};
	return [busy, act];
}
