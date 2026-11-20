// Connect Azure's words and choices, apart from the card that shows them.

import type { AzureSubscription, CloudSpec } from "./types.ts";

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;
const FLOW = "dine.azure-flow.";

/** Remembers Connect Azure `id`, begun on machine `machine`, for when Microsoft sends the browser back. */
export const rememberAzureFlow = (store: Store, machine: string, id: string) => store.setItem(FLOW + machine, id);
/** The Connect Azure begun on `machine` in this browser, if any. */
export const azureFlowFor = (store: Store, machine: string): string | null => store.getItem(FLOW + machine);
export const forgetAzureFlow = (store: Store, machine: string) => store.removeItem(FLOW + machine);

/** A subscription's scope, or one of its resource groups'. */
export const scopeOf = (subscription: string, group: string | null) => (group ? `/subscriptions/${subscription}/resourceGroups/${group}` : `/subscriptions/${subscription}`);

/** A scope in words, naming the subscription as the sign-in listed it, else by the start of its id. */
export function scopeWords(scope: string, subs: AzureSubscription[] = []): string {
	const [, , sub = "", , group] = scope.split("/");
	const named = subs.find((s) => s.id === sub)?.name;
	const subWords = named ?? `subscription ${sub.slice(0, 8)}`;
	if (group) return `resource group ${group} in ${subWords}`;
	return named ? `the whole subscription ${named}` : `the whole ${subWords}`;
}

const RESOURCE_WORDS: Record<string, string> = { arm: "Resource Manager", storage: "Storage", keyvault: "Key Vault", graph: "Microsoft Graph", loganalytics: "Log Analytics" };

const and = (l: string[]) => (l.length < 2 ? l.join("") : `${l.slice(0, -1).join(", ")} and ${l[l.length - 1]}`);

/** Everything a role assignment will be, said before the person agrees. */
export function grantLine(app: { label: string; client_id: string }, role: string, scope: string, subs: AzureSubscription[], resources: string[]): string {
	const what = and(resources.map((r) => RESOURCE_WORDS[r] ?? r));
	return `dine gives its app ${app.label} (application ${app.client_id}) the role ${role} on ${scopeWords(scope, subs)}, signed in as you. Agents you grant this account get hour-long tokens for ${what} that act with that role only; sandboxes see placeholders.`;
}

/** Why the choice cannot be sent yet, if it cannot. */
export function chooseWhy(subscription: string, role: string, custom: string): string | undefined {
	if (!subscription) return "Pick a subscription";
	if (!role) return "Pick what agents may do";
	if (role === "custom" && !custom.trim()) return "Type the role's name or id";
	return undefined;
}

/** What an account Connect Azure made may do, in one line. */
export function accountLine(spec: CloudSpec): string {
	if (spec.provider !== "azure" || !spec.connect) return "";
	const a = spec.connect.assignments;
	if (!a.length) return "Holds a role it had before dine connected it";
	return a.map((x) => `${x.role} on ${scopeWords(x.scope)}`).join("; ");
}

/** What stays in Azure once dine forgets the account, and the commands that remove it. */
export function stays(spec: CloudSpec): { text: string; commands: string[] } {
	if (spec.provider !== "azure" || !spec.connect) return { text: "", commands: [] };
	const commands = [...spec.connect.assignments.map((a) => `az role assignment delete --ids ${a.id}`), `az ad sp delete --id ${spec.client_id}`];
	return {
		text: "The role dine gave stays in Azure, and the app's identity stays in your directory's Enterprise applications. Disconnect signs in to remove the role; to remove them yourself:",
		commands,
	};
}

/** Adds dine's certificate (saved as dine-azure.pem) to the owner's Entra app. */
export const certCommand = (clientId: string) => `az ad app credential reset --id ${clientId} --cert @dine-azure.pem --append`;

/** The Graph permissions Set up Azure may ask for, least first. */
export const SETUP_PERMISSIONS = [
	{ key: "create", name: "AppRegistration.Create", detail: "Lets dine create app registrations as you: Microsoft Graph's least permission for making an app.." },
	{ key: "all", name: "Application.ReadWrite.All", detail: "Lets dine create, read and change every app registration as you. Only for a directory that refuses the first; needs an admin to consent." },
] as const;
