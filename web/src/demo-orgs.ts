// The demo's repository owners: fictional orgs with logos of their own, and alice, the signed-in person, with her
// demo face. Registered with the app's owner pictures so the demo never asks GitHub for a real account's picture.
import { DEMO_FACE } from "./demo-avatar.ts";
import { setOwnerPicture } from "./repos.ts";

const tile = (ground: string, mark: string) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="${ground}"/>${mark}</svg>`;

/** Each fictional org's logo: a tile in its brand colour with a simple mark that still reads at 14 px. */
export const DEMO_ORG_LOGOS: Record<string, string> = {
	// acme: two peaks, the nearer one solid.
	acme: tile("#0E7A61", `<path fill="#FFFFFF" fill-opacity=".55" d="M30 48 42 26 56 48Z"/><path fill="#FFFFFF" d="M8 48 25 17 42 48Z"/>`),
	// example-org: a ring with a body in orbit.
	"example-org": tile("#3D47C9", `<circle cx="30" cy="34" r="13" fill="none" stroke="#FFFFFF" stroke-width="7"/><circle cx="46" cy="18" r="6" fill="#FFC857"/>`),
};

/** Shows each demo owner's own picture wherever a repository's owner is drawn. */
export function showDemoOwners(): void {
	for (const [org, svg] of Object.entries(DEMO_ORG_LOGOS)) setOwnerPicture(org, `data:image/svg+xml,${encodeURIComponent(svg)}`);
	setOwnerPicture("alice", DEMO_FACE);
}
