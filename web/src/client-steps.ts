// How to make a provider's OAuth client, as the client form lists it, and a
// provider card's connections split into signed-in accounts and API tokens
// (Cloudflare has both).

import type { CredInfo } from "./types.ts";

export interface Steps {
	/** Before the redirect address. */
	before: string[];
	/** Introduces the redirect address to copy. */
	redirect: string;
	after: string[];
	/** What a client ID looks like. */
	idPlaceholder: string;
}

/** `scopes`: every scope the provider's presets use, for the client's scope list. */
export function clientSteps(provider: string, scopes: string[]): Steps {
	if (provider === "cloudflare")
		return {
			before: ["In the Cloudflare dashboard, Manage Account > OAuth clients > Create client (you need to be an administrator of the account)."],
			redirect: "Grant type Authorization code, response type code. Add this exact redirect URL:",
			after: [`Token authentication method client_secret_post. Scopes: user:read and those of the access you will connect (${[...new Set(scopes)].join(", ")}). dine adds offline_access itself.`, "Copy the client ID and secret here. The client stays private: only members of its account can use it."],
			idPlaceholder: "Client ID from Cloudflare",
		};
	return {
		before: ["In the Google Cloud console, Google Auth Platform: set Branding and Audience, and add the scopes under Data Access. Enable the Gmail, Drive, Docs and Calendar APIs you will use."],
		redirect: "Clients, Create client, type Web application. Add this exact Authorized redirect URI:",
		after: ['An app in "Testing" gets refresh tokens that expire after 7 days, so connections ask to be reconnected weekly. "In production" (or Internal, for a Workspace organization) does not.'],
		idPlaceholder: "1234-abc.apps.googleusercontent.com",
	};
}

/** Signed-in accounts (refreshed by dine) and pasted API tokens. */
export function splitConnections(cs: CredInfo[]): { accounts: CredInfo[]; tokens: CredInfo[] } {
	return { accounts: cs.filter((c) => c.oauth), tokens: cs.filter((c) => !c.oauth) };
}
