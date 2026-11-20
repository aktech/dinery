// The demo's SSH keys (?demo=agents): two keys, one with a pinned host key
// and a few signatures, so Settings > Credentials shows them without a
// machine. Adding, changing hosts, pinning and removing work in memory.

import type { CredInfo, Request, Response, SshUse } from "./types.ts";

const now = () => Math.floor(Date.now() / 1000);
const t0 = now();

let keys: CredInfo[] = [
	{
		name: "lab-server",
		env: "SSH_AUTH_SOCK",
		hosts: [],
		added: t0 - 86400 * 3,
		ssh: {
			label: "Lab server",
			public: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl Lab server",
			fingerprint: "SHA256:Ff8sJq3cU0kQ9mXbVv2r7pL1aZy6NwTn4oHdE5gRtIc",
			hosts: ["lab.example.com", "10.0.0.0/24"],
			known_hosts: [{ host: "lab.example.com", port: 22, key: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIB4bq0zK9yFh2Vt8m1Lw6pXcR3sNuJdE7aQoGfY5iTkM", from: "workstation", at: t0 - 86400 * 2 }],
		},
	},
	{
		name: "git-deploy",
		env: "SSH_AUTH_SOCK",
		hosts: [],
		added: t0 - 86400 * 20,
		ssh: {
			label: "Git deploy",
			public: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK7dN2pQx8vB3sLmY4wZ6cR1tJ9hF0gUeOaVnXyMiPqS deploy@example.com",
			fingerprint: "SHA256:k2Lq9VbX7mRt4sYwN1cZp8aJd3FhG6uE0oTiK5nMyWe",
			hosts: ["git@git.example.org:2222"],
			known_hosts: [],
		},
	},
];

let uses: SshUse[] = [
	{ at_ms: (t0 - 300) * 1000, key: "lab-server", workspace: "a1b2c3d4", machine: "workstation", user: "alice", host: "lab.example.com", port: 22 },
	{ at_ms: (t0 - 3600) * 1000, key: "lab-server", workspace: "a1b2c3d4", machine: "workstation", user: "root", host: "nas.example.net", port: 22, refused: "nas.example.net is not one of this key's hosts" },
	{ at_ms: (t0 - 7200) * 1000, key: "lab-server", workspace: "a1b2c3d4", machine: "workstation", user: "alice", host: "10.0.0.20", port: 22 },
];

/** The demo's SSH keys, as cred_list lists them. */
export function demoSshKeys(): CredInfo[] {
	return keys;
}

const change = (name: string, f: (c: CredInfo) => CredInfo) => (keys = keys.map((c) => (c.name === name ? f(c) : c)));

/** The answer to an SSH key request, or null for any other. */
export function demoSsh(req: Request): Response | null {
	switch (req.op) {
		case "ssh_key_add": {
			if (keys.some((c) => c.name === req.name)) return { result: "error", message: `a credential named ${req.name} exists already; pick another name or remove it first` };
			if (req.private_key?.includes("ENCRYPTED") && !req.passphrase) return { result: "error", message: "this key is protected by a passphrase: give it to import the key" };
			const label = req.label || req.name;
			const key: CredInfo = {
				name: req.name,
				env: "SSH_AUTH_SOCK",
				hosts: [],
				added: now(),
				ssh: { label, public: `ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGdemo${req.name.replace(/[^a-z0-9]/g, "")}0000000000000000000 ${label}`, fingerprint: "SHA256:demoNewKey0000000000000000000000000000000", hosts: req.hosts, known_hosts: [] },
			};
			keys = [...keys, key];
			return { result: "ssh_key", key: { ...key, grant_by_default: false } };
		}
		case "ssh_key_hosts":
			change(req.name, (c) => ({ ...c, ssh: { ...c.ssh!, hosts: req.hosts } }));
			return { result: "ok" };
		case "ssh_key_pin": {
			const c = keys.find((x) => x.name === req.name);
			if (c?.ssh?.known_hosts.some((h) => h.host === req.host && h.port === req.port)) return { result: "error", message: `${req.host}:${req.port} has a pinned host key already: unpin it first` };
			change(req.name, (c) => ({ ...c, ssh: { ...c.ssh!, known_hosts: [...c.ssh!.known_hosts, ...req.keys.map((key) => ({ host: req.host, port: req.port, key, at: now() }))] } }));
			return { result: "ok" };
		}
		case "ssh_key_unpin":
			change(req.name, (c) => ({ ...c, ssh: { ...c.ssh!, known_hosts: c.ssh!.known_hosts.filter((h) => !(h.host === req.host && h.port === req.port)) } }));
			return { result: "ok" };
		case "ssh_use_list":
			return { result: "ssh_uses", uses: uses.filter((u) => !req.key || u.key === req.key) };
		case "cred_remove":
			if (!keys.some((c) => c.name === req.name)) return null;
			keys = keys.filter((c) => c.name !== req.name);
			uses = uses.filter((u) => u.key !== req.name);
			return { result: "ok" };
		default:
			return null;
	}
}
