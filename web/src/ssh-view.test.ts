import { test } from "node:test";
import assert from "node:assert/strict";
import { needsPassphrase, parseSshHosts, shortKey, sshAddRequest, sshKeyName, sshPinRequest, sshUseTarget } from "./ssh-view.ts";

test("a new key is generated on the machine, or a key file imported with its passphrase only when one is typed", () => {
	assert.deepEqual(sshAddRequest({ label: " Lab server ", hosts: "lab.example.com", privateKey: "", passphrase: "" }, ["lab-server"]), {
		request: { op: "ssh_key_add", name: "lab-server-2", label: "Lab server", hosts: ["lab.example.com"] },
	});
	const file = "-----BEGIN OPENSSH PRIVATE KEY-----\nAAAA\n-----END OPENSSH PRIVATE KEY-----\n";
	assert.deepEqual(sshAddRequest({ label: "Git", hosts: "git@git.example.org", privateKey: file, passphrase: "pw" }, []).request, {
		op: "ssh_key_add",
		name: "git",
		label: "Git",
		private_key: file,
		passphrase: "pw",
		hosts: ["git@git.example.org"],
	});
	assert.equal(sshAddRequest({ label: "Git", hosts: "", privateKey: file, passphrase: "" }, []).request?.passphrase, undefined);
	assert.match(sshAddRequest({ label: "Git", hosts: "nas", privateKey: "", passphrase: "" }, []).problem ?? "", /nas is not an SSH host/);
	assert.equal(sshAddRequest({ label: " ", hosts: "", privateKey: "", passphrase: "" }, []).problem, "Give it a label, such as Lab server");
	assert.equal(sshAddRequest({ label: "Git", hosts: "", privateKey: "ssh-ed25519 AAAA alice@example.com", passphrase: "" }, []).problem, "That is a public key: paste the private key file (it starts with -----BEGIN)");
});

test("a pasted host key is pinned for one host and port, from known_hosts or ssh-keyscan lines", () => {
	const ed = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
	assert.deepEqual(sshPinRequest("lab-server", "lab.example.com", ed), { request: { op: "ssh_key_pin", name: "lab-server", host: "lab.example.com", port: 22, keys: [ed] } });
	// ssh-keyscan prints the host first, and comments; a port goes in brackets.
	assert.deepEqual(sshPinRequest("lab-server", "", `# lab.example.com:2222 SSH-2.0-OpenSSH\n[lab.example.com]:2222 ${ed}\n[lab.example.com]:2222 ${ed} extra`).request, { op: "ssh_key_pin", name: "lab-server", host: "lab.example.com", port: 2222, keys: [ed] });
	assert.deepEqual(sshPinRequest("k", "Lab.example.com:2200", ed).request?.port, 2200);
	assert.equal(sshPinRequest("k", "lab.example.com", "").problem, "Paste the host's key: a line such as ssh-ed25519 AAAA...");
	assert.equal(sshPinRequest("k", "lab.example.com", "not a key").problem, "Paste the host's key: a line such as ssh-ed25519 AAAA...");
	assert.equal(sshPinRequest("k", "", ed).problem, "Name the host this key is for");
	assert.match(sshPinRequest("k", "10.0.0.0/8", ed).problem ?? "", /one host/);
});

test("a pinned key reads as its type and its last characters; a signature as who logged in where, and how it ended", () => {
	assert.equal(shortKey("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"), "ssh-ed25519 …h2l9GKJl");
	const u = { at_ms: 1, key: "lab-server", workspace: "ws-1", machine: "laptop", user: "alice", host: "lab.example.com", port: 22 };
	assert.equal(sshUseTarget(u), "alice@lab.example.com");
	assert.equal(sshUseTarget({ ...u, port: 2222 }), "alice@lab.example.com:2222");
	assert.equal(sshUseTarget({ at_ms: 1, key: "k", workspace: "w", machine: "m" }), "an unnamed host");
});

test("the machine's answer to a locked key file asks for its passphrase", () => {
	assert.equal(needsPassphrase("this key is protected by a passphrase: give it to import the key"), true);
	assert.equal(needsPassphrase("the passphrase does not open this key"), false);
});

test("a key's vault name comes from its label: lowercase letters, digits and -, at most 40, unused", () => {
	assert.equal(sshKeyName("Lab server", []), "lab-server");
	assert.equal(sshKeyName("  Alice's Laptop (2024)!  ", []), "alice-s-laptop-2024");
	assert.equal(sshKeyName("", []), "ssh-key");
	assert.equal(sshKeyName("ÄÖ", []), "ssh-key");
	assert.equal(sshKeyName("x".repeat(60), []).length, 40);
	assert.equal(sshKeyName("Lab server", ["lab-server"]), "lab-server-2");
	assert.equal(sshKeyName("Lab server", ["lab-server", "lab-server-2"]), "lab-server-3");
	assert.equal(sshKeyName("y".repeat(60), ["y".repeat(40)]), `${"y".repeat(38)}-2`);
});

test("hosts are checked as the machine checks them, and kept written its way, each once", () => {
	for (const [given, kept] of [
		["lab.example.com", "lab.example.com"],
		["Lab.Example.com:2222", "lab.example.com:2222"],
		["git@git.example.org", "git@git.example.org"],
		["10.0.0.10", "10.0.0.10"],
		["10.0.0.0/24", "10.0.0.0/24"],
		["alice@10.0.0.5:22", "alice@10.0.0.5"],
		["[fd00::5]:2200", "[fd00::5]:2200"],
		["[fd00::5]:22", "fd00::5"],
		["fd00:0:0::5", "fd00::5"],
		["fd00::/8", "fd00::/8"],
		["*.lab.example.com", "*.lab.example.com"],
	]) assert.deepEqual(parseSshHosts(given), { hosts: [kept] }, given);
	for (const bad of ["nas", "a_b.example.com", "host.example.com:0", "host.example.com:99999", "@host.example.com", "-x@host.example.com", "10.0.0.0/33", "*.com", "host.example.com:22:22", "300.1.1.1", "[fd00::5]x"]) {
		assert.match(parseSshHosts(bad).problem ?? "", /is not an SSH host/, bad);
	}
	assert.deepEqual(parseSshHosts(" Lab.example.com, lab.example.com:22\n10.0.0.0/8 "), { hosts: ["lab.example.com", "10.0.0.0/8"] });
	assert.deepEqual(parseSshHosts(""), { hosts: [] });
	assert.match(parseSshHosts(Array.from({ length: 65 }, (_, i) => `h${i}.example.com`).join(" ")).problem ?? "", /at most 64/);
});
