// A person's avatar. dined finds the picture (the one their sign-in provider
// gave, else their GitHub account's) and sends it as a data: URL, so the
// browser never contacts a third party and the content security policy stays
// as it is. Without one, the app draws the person's initials on a colour
// taken from their email: no request at all.

import type { Dine } from "./dine";

export type AvatarSource = "sign_in" | "github";
/** The signed-in person's picture; `login` is the GitHub account of a GitHub one. */
export type AvatarData = { login: string | null; image: string; source: AvatarSource | null };

/** The most characters of a data URL shown (dined passes on 256 KiB, which is about 350k in base64). */
const MAX_URL = 360_000;

/** The picture only when it is a base64 raster data URL; nothing else is ever put in an img. */
export function safeImage(s: unknown): string | null {
	return typeof s === "string" && s.length <= MAX_URL && /^data:image\/(png|jpeg|gif|webp);base64,[A-Za-z0-9+/]+=*$/.test(s) ? s : null;
}

const onlineMachine = (dine: Dine) => [...dine.states.values()].find((s) => s.link === "online")?.machine;

/** Asks the first online machine for the signed-in person's avatar; null when there is none to show. */
export async function loadAvatar(dine: Dine): Promise<AvatarData | null> {
	const machine = onlineMachine(dine);
	if (!machine) return null;
	try {
		const r = await dine.request(machine, { op: "avatar" });
		const image = r.result === "avatar" ? safeImage(r.image) : null;
		return r.result === "avatar" && image ? { login: r.login ?? null, image, source: r.source ?? null } : null;
	} catch {
		return null;
	}
}

const key = (email: string) => email.trim().toLowerCase();

/** The letters drawn for a person: the first and last word of their name, else the first two parts of their email's name ("alice.smith" gives AS). */
export function initials(email: string, name?: string | null): string {
	const words = (name ?? "").trim().split(/\s+/).filter(Boolean);
	const parts = words.length ? words : key(email).split("@")[0].split(/[._+-]+/).filter(Boolean);
	const first = (w: string | undefined) => (w ? [...w][0].toUpperCase() : "");
	return first(parts[0]) + (parts.length > 1 ? first(parts[parts.length - 1]) : "") || "?";
}

/** A hue from the email (FNV-1a), the same for a person on every page and device. */
export function avatarHue(email: string): number {
	let h = 2166136261;
	for (const c of key(email)) h = Math.imul(h ^ c.codePointAt(0)!, 16777619) >>> 0;
	return h % 360;
}

/** The initials' ground and ink for a hue in each theme; every hue meets WCAG AA (avatar.test.ts). */
export function avatarColors(hue: number): Record<"light" | "dark", { bg: string; fg: string }> {
	return {
		light: { bg: `hsl(${hue} 70% 88%)`, fg: `hsl(${hue} 70% 24%)` },
		dark: { bg: `hsl(${hue} 40% 24%)`, fg: `hsl(${hue} 80% 86%)` },
	};
}

export type Face = { kind: "image"; src: string } | { kind: "initials"; letters: string; hue: number };

/** What to draw: the picture, or the initials when there is none or it failed to load. */
export function avatarFace(image: string | null, failed: boolean, email: string, name?: string | null): Face {
	return image && !failed ? { kind: "image", src: image } : { kind: "initials", letters: initials(email, name), hue: avatarHue(email) };
}

// Other people's pictures, by lower-case email: asked for once per page load.
const people = new Map<string, Promise<string | null>>();
const known = new Map<string, string | null>();
const peopleListeners = new Set<() => void>();

/** A listed person's picture (null: none, the initials show). Asked of the first online machine once, then kept. */
export function userAvatar(dine: Dine, email: string): Promise<string | null> {
	const k = key(email);
	const asked = people.get(k);
	if (asked) return asked;
	const machine = onlineMachine(dine);
	if (!machine) return Promise.resolve(null);
	const p = dine.request(machine, { op: "user_avatar", email: k }).then(
		(r) => (r.result === "avatar" ? safeImage(r.image) : null),
		() => null,
	);
	people.set(k, p);
	void p.then((img) => {
		known.set(k, img);
		peopleListeners.forEach((l) => l());
	});
	return p;
}

/** The picture loaded so far for `email` (undefined: not yet). */
export const knownUserAvatar = (email: string) => known.get(key(email));

export function onUserAvatar(l: () => void): () => void {
	peopleListeners.add(l);
	return () => peopleListeners.delete(l);
}

let cached: AvatarData | null | undefined;
const listeners = new Set<() => void>();

/** The avatar loaded so far (undefined: not asked yet). */
export const currentAvatar = () => cached;

/** Loads it once online machine is there, and again after `forget`. */
export async function ensureAvatar(dine: Dine): Promise<void> {
	if (cached !== undefined) return;
	if (!onlineMachine(dine)) return;
	cached = null; // one request at a time
	cached = await loadAvatar(dine);
	listeners.forEach((l) => l());
}

/** Drops what was loaded, after the person changes their GitHub account. */
export function forgetAvatar(): void {
	cached = undefined;
	people.clear();
	known.clear();
	listeners.forEach((l) => l());
	peopleListeners.forEach((l) => l());
}

export function onAvatar(l: () => void): () => void {
	listeners.add(l);
	return () => listeners.delete(l);
}
