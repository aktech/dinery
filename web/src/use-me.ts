// Who the machines take the signed-in person to be: their email (null for a
// device, which names no one) and role, asked of the given online machine.

import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { MachineInfo, Role } from "./types";

export type Me = { email: string | null; role: Role };

/** Null until `machine` answers, or while there is none. */
export function useMe(dine: Dine, machine: MachineInfo | undefined): Me | null {
	const [me, setMe] = useState<Me | null>(null);
	useEffect(() => {
		if (machine) void dine.request(machine, { op: "me" }).then((r) => r.result === "me" && setMe({ email: r.email, role: r.role }), () => {});
	}, [machine?.id]);
	return me;
}
