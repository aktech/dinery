import { test } from "node:test";
import assert from "node:assert/strict";
import type { Dine, Link, MachineState } from "./dine.ts";
import { avatarColors, avatarFace, avatarHue, initials, loadAvatar, safeImage, userAvatar } from "./avatar.ts";

const PNG = "data:image/png;base64,iVBORw0KGgo=";

function fakeDine(links: Link[], reply: unknown) {
	const asked: string[] = [];
	const states = new Map<string, MachineState>(links.map((link, i) => [`m${i}`, { machine: { id: `m${i}`, name: `box${i}`, relay: "" }, link, error: null, workspaces: [] }]));
	const dine = {
		states,
		request: async (m: { id: string }) => {
			asked.push(m.id);
			if (reply instanceof Error) throw reply;
			return reply;
		},
	} as unknown as Dine;
	return { dine, asked };
}

test("the avatar is read from the first online machine", async () => {
	const f = fakeDine(["connecting", "online", "online"], { result: "avatar", login: "alice", image: PNG, source: "github" });
	assert.deepEqual(await loadAvatar(f.dine), { login: "alice", image: PNG, source: "github" });
	assert.deepEqual(f.asked, ["m1"]);
	// A sign-in picture has no GitHub account.
	const s = fakeDine(["online"], { result: "avatar", login: null, image: PNG, source: "sign_in" });
	assert.deepEqual(await loadAvatar(s.dine), { login: null, image: PNG, source: "sign_in" });
});

test("no online machine, an error, or no picture gives no avatar", async () => {
	assert.equal(await loadAvatar(fakeDine(["offline"], { result: "avatar", login: "a", image: PNG }).dine), null);
	assert.equal(await loadAvatar(fakeDine(["online"], { result: "error", message: "nope" }).dine), null);
	assert.equal(await loadAvatar(fakeDine(["online"], new Error("down")).dine), null);
	assert.equal(await loadAvatar(fakeDine(["online"], { result: "avatar", login: null, image: null, source: null }).dine), null);
});

test("a person's picture is asked for once, by email, and only a safe one is kept", async () => {
	const f = fakeDine(["online"], { result: "avatar", login: null, image: PNG, source: "sign_in" });
	assert.equal(await userAvatar(f.dine, " Bob@Example.com "), PNG);
	assert.equal(await userAvatar(f.dine, "bob@example.com"), PNG);
	assert.deepEqual(f.asked, ["m0"], "the second ask is answered from memory");
	assert.equal(await userAvatar(fakeDine(["online"], { result: "avatar", login: null, image: "https://evil.example/x.png", source: "sign_in" }).dine, "carol@example.com"), null);
	assert.equal(await userAvatar(fakeDine(["online"], new Error("down")).dine, "dave@example.com"), null);
	// Offline: not asked, and asked again once a machine is online.
	const off = fakeDine(["offline"], { result: "avatar", login: null, image: PNG, source: "github" });
	assert.equal(await userAvatar(off.dine, "erin@example.com"), null);
	assert.deepEqual(off.asked, []);
	assert.equal(await userAvatar(fakeDine(["online"], { result: "avatar", login: null, image: PNG, source: "github" }).dine, "erin@example.com"), PNG);
});

test("initials come from the name, else from the email's parts", () => {
	assert.equal(initials("alice@example.com", "Alice Example"), "AE");
	assert.equal(initials("alice@example.com", "  alice  "), "A");
	assert.equal(initials("alice@example.com", "Ana María de la Cruz"), "AC");
	assert.equal(initials("alice.smith@example.com"), "AS");
	assert.equal(initials("bob_jones-x@example.com"), "BX");
	assert.equal(initials("carol@example.com"), "C");
	assert.equal(initials("élodie@example.com"), "É");
	assert.equal(initials("", ""), "?");
});

test("a person's colour is the same everywhere and differs between people", () => {
	assert.equal(avatarHue("Alice@Example.com "), avatarHue("alice@example.com"));
	const hues = new Set(["alice", "bob", "carol", "dave", "erin", "frank"].map((n) => avatarHue(`${n}@example.com`)));
	assert.ok(hues.size >= 5, `${hues.size} distinct hues`);
	for (const h of hues) assert.ok(Number.isInteger(h) && h >= 0 && h < 360);
});

/** WCAG relative luminance of an hsl(h s% l%) colour. */
function lum(hsl: string): number {
	const [h, s, l] = hsl.match(/[\d.]+/g)!.map(Number);
	const a = (s / 100) * Math.min(l / 100, 1 - l / 100);
	const f = (n: number) => {
		const k = (n + h / 30) % 12;
		const c = l / 100 - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
		return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
	};
	return 0.2126 * f(0) + 0.7152 * f(8) + 0.0722 * f(4);
}

test("initials are readable on their colour for every hue, in both themes (WCAG AA 4.5:1)", () => {
	for (let h = 0; h < 360; h++) {
		for (const [theme, { bg, fg }] of Object.entries(avatarColors(h))) {
			const [a, b] = [lum(bg), lum(fg)].sort((x, y) => y - x);
			const ratio = (a + 0.05) / (b + 0.05);
			assert.ok(ratio >= 4.5, `hue ${h} ${theme}: ${ratio.toFixed(2)}`);
		}
	}
});

test("only a small base64 raster data URL is ever shown", async () => {
	assert.equal(safeImage(PNG), PNG);
	for (const bad of ["https://avatars.githubusercontent.com/u/1", "data:image/svg+xml;base64,PHN2Zz4=", "data:text/html;base64,PGI+", "javascript:alert(1)", `data:image/png;base64,${"A".repeat(400_000)}`, "", null, 7]) {
		assert.equal(safeImage(bad), null, String(bad).slice(0, 40));
	}
	// A reply carrying an unsafe image is treated as having none.
	const f = fakeDine(["online"], { result: "avatar", login: "alice", image: "https://evil.example/x.png" });
	assert.equal(await loadAvatar(f.dine), null);
});

test("the initials show when there is no picture or it failed to load", () => {
	assert.deepEqual(avatarFace(PNG, false, "alice@example.com", "Alice Example"), { kind: "image", src: PNG });
	const drawn = { kind: "initials", letters: "AE", hue: avatarHue("alice@example.com") };
	assert.deepEqual(avatarFace(PNG, true, "alice@example.com", "Alice Example"), drawn);
	assert.deepEqual(avatarFace(null, false, "alice@example.com", "Alice Example"), drawn);
	assert.deepEqual(avatarFace(null, false, "", ""), { kind: "initials", letters: "?", hue: avatarHue("") });
});
