// Connect Google Cloud's words and choices, apart from the card that shows
// them. The machine checks every role again (crates/dine/src/gcp_setup.rs);
// these only say why not before Google is opened.

import type { CloudSpec } from "./types.ts";

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem">;
const FLOW = "dine.gcp-flow.";

export type Choice = "read-only" | "cloud-run" | "storage" | "custom";

/** The presets, as the machine has them (gcp_setup::PRESETS). */
export const PRESETS: { id: Exclude<Choice, "custom">; label: string; detail: string; roles: string[]; actAs: boolean }[] = [
	{ id: "read-only", label: "Read-only", detail: "roles/viewer: see the project's resources, change nothing.", roles: ["roles/viewer"], actAs: false },
	{ id: "cloud-run", label: "Deploy to Cloud Run", detail: "A role dine makes with only Cloud Run service deploy permissions, and roles/artifactregistry.writer, deploying as a runtime service account of its own that holds no roles.", roles: ["roles/artifactregistry.writer"], actAs: true },
	{ id: "storage", label: "Cloud Storage objects", detail: "roles/storage.objectUser: read, write and delete objects in the project's buckets, not their access.", roles: ["roles/storage.objectUser"], actAs: false },
];

/** The permissions of the role dine makes for Deploy to Cloud Run (gcp_setup::RUN_DEPLOYER). */
export const RUN_DEPLOYER = ["run.services.create", "run.services.get", "run.services.list", "run.services.update", "run.services.delete", "run.revisions.get", "run.revisions.list", "run.revisions.delete", "run.configurations.get", "run.configurations.list", "run.routes.get", "run.routes.list", "run.locations.list", "run.operations.get", "run.operations.list", "resourcemanager.projects.get"];

/** Roles that would let agents give themselves more than was picked: refused by the machine. */
const REFUSED = new Set([
	"roles/owner",
	"roles/editor",
	"roles/iam.serviceAccountTokenCreator",
	"roles/iam.serviceAccountKeyAdmin",
	"roles/iam.serviceAccountAdmin",
	"roles/iam.serviceAccountUser",
	"roles/iam.workloadIdentityUser",
	"roles/iam.workloadIdentityPoolAdmin",
	"roles/iam.securityAdmin",
	"roles/iam.roleAdmin",
	"roles/iam.organizationRoleAdmin",
	"roles/resourcemanager.projectIamAdmin",
	"roles/resourcemanager.organizationAdmin",
	"roles/resourcemanager.folderAdmin",
]);

/** The roles a choice grants; `custom` is one role per line. */
export function rolesFor(choice: Choice, custom: string): string[] {
	if (choice !== "custom") return PRESETS.find((p) => p.id === choice)!.roles;
	return [...new Set(custom.split("\n").map((l) => l.trim()).filter(Boolean))];
}

const ROLE = /^(roles\/[A-Za-z0-9._]{1,100}|(projects|organizations)\/[a-z0-9-]{1,64}\/roles\/[A-Za-z0-9._]{1,100})$/;

/** Why Continue cannot be pressed yet, if it cannot. */
export function beginWhy(project: string, roles: string[]): string | undefined {
	if (!/^[a-z][a-z0-9-]{5,29}$/.test(project.trim())) return "Type the project's id, such as demo-project";
	if (!roles.length) return "Type at least one role";
	const bad = roles.find((r) => !ROLE.test(r));
	if (bad) return `${bad} is not a role such as roles/viewer`;
	const up = roles.find((r) => REFUSED.has(r));
	if (up) return `${up} gives agents more than you pick (it can mint credentials or change IAM): pick narrower roles`;
	return undefined;
}

/** Everything that will be made and asked, said before Google is opened. */
export function planLines(project: string, roles: string[], actAs: boolean): string[] {
	const where = project ? `project ${project}` : "the project";
	const lines = [
		`A workload identity pool in ${where} that trusts only dine's own key: no Google key is made or kept.`,
		"A service account only dine may act as.",
		`For it, on ${where}: ${roles.length ? roles.join(", ") : "the roles you type"}.`,
	];
	if (actAs) {
		lines.push(`A role of dine's own in ${where}, with only: ${RUN_DEPLOYER.join(", ")}.`);
		lines.push("A runtime service account with no roles that Cloud Run services are deployed as; dine's service account may act as that one only.");
	}
	lines.push("Before anything is made, dine reads each role's permissions from Google and stops if one could change IAM, act as other service accounts or mint credentials.");
	lines.push("Google asks you once for access to Google Cloud (cloud-platform) to make these; dine uses it only now and revokes it at once.");
	return lines;
}

/** What a keyless account may do, in one line. */
export function accountLine(spec: CloudSpec): string {
	if (spec.provider !== "gcp" || !spec.federation) return "";
	const roles = spec.federation.roles ?? [];
	return ["No key", roles.length ? roles.join(", ") : "", `project ${spec.project_id}`].filter(Boolean).join(" · ");
}

/** What stays in the project once dine forgets the account, and the commands that remove it. */
export function stays(spec: CloudSpec): { text: string; commands: string[] } {
	if (spec.provider !== "gcp" || !spec.federation) return { text: "", commands: [] };
	const f = spec.federation;
	const p = spec.project_id;
	const sa = spec.client_email;
	const commands = (f.roles ?? []).map((r) => `gcloud projects remove-iam-policy-binding ${p} --member=serviceAccount:${sa} --role=${r}`);
	for (const r of (f.roles ?? []).filter((r) => r.includes("/roles/dineRunDeployer_"))) commands.push(`gcloud iam roles delete ${r.split("/").pop()} --project=${p}`);
	if (f.act_as) commands.push(`gcloud iam service-accounts delete ${f.act_as} --project=${p}`);
	commands.push(`gcloud iam service-accounts delete ${sa} --project=${p}`, `gcloud iam workload-identity-pools delete ${f.pool} --location=global --project=${p}`);
	return {
		text: "Disconnecting deletes dine's key, so dine can no longer reach the project. dine's pool, service account and roles stay in it until you remove them:",
		commands,
	};
}

/** Remembers Connect Google Cloud `id`, begun on `machine`, for when Google sends the browser back. */
export const rememberGcpFlow = (store: Store, machine: string, id: string) => store.setItem(FLOW + machine, id);
export const gcpFlowFor = (store: Store, machine: string): string | null => store.getItem(FLOW + machine);
export const forgetGcpFlow = (store: Store, machine: string) => store.removeItem(FLOW + machine);
