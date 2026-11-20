// What the Credentials page and a sandbox's audit log say about Kubernetes
// clusters: limits in words, the kubeconfig sent once to the machine, and
// one line per audited request.

import type { AuditEntry, KubeInfo, Request } from "./types.ts";

/** Which namespaces agents may use. */
export function kubeNamespaces(k: KubeInfo): string {
	return k.namespaces.length === 0 ? "Every namespace" : `${k.namespaces.length === 1 ? "Namespace" : "Namespaces"} ${k.namespaces.join(", ")}`;
}

/** Which namespaces agents may use, and whether they may change anything. */
export function kubeLimits(k: KubeInfo): string {
	return `${kubeNamespaces(k)} · ${k.read_only ? "Read-only" : "Can change"}`;
}

/** The server's host and port, as people name a cluster. */
export function kubeHost(server: string): string {
	try {
		return new URL(server).host || server;
	} catch {
		return server;
	}
}

const NAMESPACE = /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/;

/** Namespaces typed as a list (commas or spaces), each once, checked as Kubernetes names them. */
export function parseNamespaces(text: string): { namespaces: string[]; problem?: string } {
	const namespaces: string[] = [];
	for (const n of text.split(/[\s,]+/).filter(Boolean)) {
		if (!NAMESPACE.test(n)) return { namespaces, problem: `${n} is not a namespace name: lowercase letters, digits and -, at most 63` };
		if (!namespaces.includes(n)) namespaces.push(n);
	}
	return { namespaces };
}

export interface KubeForm {
	kubeconfig: string;
	context: string;
	name: string;
	namespaces: string;
	readOnly: boolean;
}

/** The request that adds the cluster, or why it cannot be sent yet. */
export function kubeAddRequest(f: KubeForm): { request?: Extract<Request, { op: "kube_add" }>; problem?: string } {
	if (!f.kubeconfig.trim()) return { problem: "Paste a kubeconfig, or choose its file" };
	const ns = parseNamespaces(f.namespaces);
	if (ns.problem) return { problem: ns.problem };
	const name = f.name.trim().toLowerCase();
	const context = f.context.trim();
	return {
		request: {
			op: "kube_add",
			kubeconfig: f.kubeconfig,
			...(context ? { context } : {}),
			...(name ? { name } : {}),
			namespaces: ns.namespaces,
			read_only: f.readOnly,
		},
	};
}

/** One audited request: what was asked, of what, and how it ended. */
export function auditLine(e: AuditEntry): string {
	const what = `${e.action} ${e.resource}`;
	if (e.refused) return `${what} · refused: ${e.refused}`;
	return e.status ? `${what} · ${e.status}` : what;
}
