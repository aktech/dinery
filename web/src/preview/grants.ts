// Which grant each preview tab uses. A tab is bound to the grant that was
// current when it navigated, so opening a second preview never hands the
// first tab a tunnel to the second sandbox's port.

export interface Grant {
	secret: string;
	machine: { id: string; name: string; relay: string };
	workspace: string;
	port: number;
}

const MAX_BINDINGS = 200;

function check(g: Grant): Grant {
	const ok =
		g &&
		typeof g.secret === "string" &&
		/^[0-9a-f]{64}$/.test(g.secret) &&
		typeof g.workspace === "string" &&
		/^[a-z0-9]{8}$/.test(g.workspace) &&
		Number.isInteger(g.port) &&
		g.port > 0 &&
		g.port < 65536 &&
		g.machine &&
		typeof g.machine.id === "string" &&
		typeof g.machine.relay === "string";
	if (!ok) throw new Error("malformed grant");
	return g;
}

export class GrantBook {
	private grants: { id: number; g: Grant }[] = [];
	private bindings: [string, number][] = [];
	private next = 1;

	install(g: Grant): void {
		this.grants = [...this.grants, { id: this.next++, g: check(g) }].slice(-20);
	}

	forRequest(r: { navigate: boolean; clientId?: string; resultingClientId?: string }): Grant | null {
		const latest = this.grants[this.grants.length - 1];
		if (r.navigate && r.resultingClientId && latest) {
			this.bindings = [...this.bindings.filter(([c]) => c !== r.resultingClientId), [r.resultingClientId, latest.id] as [string, number]].slice(-MAX_BINDINGS);
			return latest.g;
		}
		const bound = this.bindings.find(([c]) => c === r.clientId);
		if (bound) return this.grants.find((x) => x.id === bound[1])?.g ?? null;
		// One grant and a client we never saw navigate (a worker restart): it can only be that one.
		return this.grants.length === 1 ? this.grants[0].g : null;
	}

	toJSON() {
		return { grants: this.grants, bindings: this.bindings, next: this.next };
	}

	static from(o: { grants: { id: number; g: Grant }[]; bindings: [string, number][]; next: number }): GrantBook {
		const b = new GrantBook();
		b.grants = (o?.grants ?? []).map((x) => ({ id: x.id, g: check(x.g) }));
		b.bindings = o?.bindings ?? [];
		b.next = o?.next ?? 1;
		return b;
	}
}
