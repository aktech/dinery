// A machine's operating system as the app draws it: which vendor logo (os-assets.ts, the vendors' own files) and a
// quiet line such as "Ubuntu 24.04". Apple's path is copied verbatim from Simple Icons (SOURCES.md); do not edit it.
import type { HostOs } from "../types";

export type OsLogo = "ubuntu" | "debian" | "fedora" | "arch" | "linux" | "apple";

/** Simple Icons' Apple mark, for macOS: Apple has no colour mark, so it draws in the text colour. */
export const APPLE_PATH = "M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701";

/** The families dine draws by name, keyed by os-release's ID; RHEL and CentOS take Fedora's logo, which they derive from. */
const FAMILY: Record<string, { logo: OsLogo; name: string }> = {
	ubuntu: { logo: "ubuntu", name: "Ubuntu" },
	debian: { logo: "debian", name: "Debian" },
	fedora: { logo: "fedora", name: "Fedora" },
	rhel: { logo: "fedora", name: "" },
	centos: { logo: "fedora", name: "" },
	arch: { logo: "arch", name: "Arch Linux" },
	macos: { logo: "apple", name: "macOS" },
};

/** Its logo: its own family's, else the first family ID_LIKE names (Pop!_OS draws Ubuntu's), else Tux. */
export function osLogo(os: HostOs): OsLogo {
	return [os.id, ...(os.like ?? [])].map((id) => FAMILY[id]?.logo).find(Boolean) ?? "linux";
}

/** Its quiet line: a family dine knows by its short name and version ("Debian 12", not "Debian GNU/Linux 12 (bookworm)"), anything else by its own name. */
export function osLabel(os: HostOs): string {
	const name = FAMILY[os.id]?.name;
	if (!name) return os.name;
	return os.version ? `${name} ${os.version}` : name;
}

/** Its hover text: the system's full name and the CPU it runs on, "Ubuntu 24.04.1 LTS, x86_64". */
export function osTitle(os: HostOs): string {
	return `${os.name}, ${os.arch}`;
}
