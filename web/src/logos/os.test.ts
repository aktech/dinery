import { test } from "node:test";
import assert from "node:assert/strict";
import { osLabel, osLogo } from "./os.ts";
import type { HostOs } from "../types.ts";

const os = (id: string, name: string, version?: string, like: string[] = []): HostOs => ({ id, name, version, like, arch: "x86_64" });

test("each distribution dine knows shows its own logo, macOS the Apple one", () => {
	assert.equal(osLogo(os("ubuntu", "Ubuntu 24.04.1 LTS", "24.04", ["debian"])), "ubuntu");
	assert.equal(osLogo(os("debian", "Debian GNU/Linux 12 (bookworm)", "12")), "debian");
	assert.equal(osLogo(os("fedora", "Fedora Linux 41 (Workstation Edition)", "41")), "fedora");
	assert.equal(osLogo(os("arch", "Arch Linux")), "arch");
	assert.equal(osLogo(os("macos", "macOS 15.6", "15.6")), "apple");
});

test("a derivative takes the first family it names, anything else is Tux", () => {
	assert.equal(osLogo(os("pop", "Pop!_OS 22.04 LTS", "22.04", ["ubuntu", "debian"])), "ubuntu");
	assert.equal(osLogo(os("raspbian", "Raspbian GNU/Linux 12", "12", ["debian"])), "debian");
	assert.equal(osLogo(os("rocky", "Rocky Linux 9.4", "9.4", ["rhel", "centos", "fedora"])), "fedora");
	assert.equal(osLogo(os("manjaro", "Manjaro Linux", undefined, ["arch"])), "arch");
	assert.equal(osLogo(os("nixos", "NixOS 24.05", "24.05")), "linux");
	assert.equal(osLogo(os("linux", "Linux")), "linux");
});

test("the quiet line is the family's name and version, or the system's own name", () => {
	assert.equal(osLabel(os("ubuntu", "Ubuntu 24.04.1 LTS", "24.04", ["debian"])), "Ubuntu 24.04");
	assert.equal(osLabel(os("debian", "Debian GNU/Linux 12 (bookworm)", "12")), "Debian 12");
	assert.equal(osLabel(os("fedora", "Fedora Linux 41 (Workstation Edition)", "41")), "Fedora 41");
	assert.equal(osLabel(os("arch", "Arch Linux")), "Arch Linux");
	assert.equal(osLabel(os("macos", "macOS 15.6", "15.6")), "macOS 15.6");
	assert.equal(osLabel(os("pop", "Pop!_OS 22.04 LTS", "22.04", ["ubuntu", "debian"])), "Pop!_OS 22.04 LTS");
	assert.equal(osLabel(os("linux", "Linux")), "Linux");
});
