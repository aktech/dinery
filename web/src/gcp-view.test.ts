// Connect Google Cloud's words and choices: the roles each choice grants,
// everything said before Google is opened, what an account may do, and what
// stays in the project once dine forgets it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { accountLine, beginWhy, forgetGcpFlow, gcpFlowFor, planLines, rememberGcpFlow, rolesFor, stays } from "./gcp-view.ts";
import type { CloudSpec } from "./types.ts";

const keyless: CloudSpec = {
	provider: "gcp",
	project_id: "demo-project",
	client_email: "dine-a1b2c3@demo-project.iam.gserviceaccount.com",
	scopes: [],
	federation: { project_number: "123456789012", pool: "dine-a1b2c3", provider: "dine", issuer: "https://dine.invalid/gcp/a1b2c3", subject: "dine:a1b2c3", roles: ["roles/artifactregistry.writer", "projects/demo-project/roles/dineRunDeployer_a1b2c3"], act_as: "dine-a1b2c3-run@demo-project.iam.gserviceaccount.com" },
};

test("each choice grants its roles; custom ones are one per line, deduplicated", () => {
	assert.deepEqual(rolesFor("read-only", ""), ["roles/viewer"]);
	assert.deepEqual(rolesFor("cloud-run", ""), ["roles/artifactregistry.writer"]);
	assert.deepEqual(rolesFor("custom", " roles/logging.viewer\n\nroles/logging.viewer\nprojects/demo-project/roles/deployer "), ["roles/logging.viewer", "projects/demo-project/roles/deployer"]);
});

test("Continue says why not until a project and roles are there, and refuses roles that escalate", () => {
	assert.equal(beginWhy("", ["roles/viewer"]), "Type the project's id, such as demo-project");
	assert.equal(beginWhy("Demo Project", ["roles/viewer"]), "Type the project's id, such as demo-project");
	assert.equal(beginWhy("demo-project", []), "Type at least one role");
	assert.match(beginWhy("demo-project", ["roles/owner"]) ?? "", /roles\/owner gives agents more/);
	assert.match(beginWhy("demo-project", ["viewer"]) ?? "", /not a role/);
	assert.equal(beginWhy("demo-project", ["roles/viewer"]), undefined);
});

test("before Google is opened, every role and everything made is said", () => {
	const lines = planLines("demo-project", rolesFor("cloud-run", ""), true);
	const all = lines.join("\n");
	assert.match(all, /workload identity pool/);
	assert.match(all, /only dine's own key/);
	assert.match(all, /service account only dine may act as/);
	assert.match(all, /role of dine's own in project demo-project, with only: run\.services\.create/);
	assert.doesNotMatch(all, /runWithOverrides/);
	assert.match(all, /roles\/artifactregistry\.writer/);
	assert.match(all, /runtime service account with no roles/);
	assert.match(all, /reads each role's permissions/);
	assert.match(all, /cloud-platform/);
	assert.match(all, /revokes/);
	assert.doesNotMatch(planLines("demo-project", ["roles/viewer"], false).join("\n"), /runtime/);
});

test("an account says it holds no key, and its roles", () => {
	assert.equal(accountLine(keyless), "No key · roles/artifactregistry.writer, projects/demo-project/roles/dineRunDeployer_a1b2c3 · project demo-project");
	assert.equal(accountLine({ provider: "gcp", project_id: "demo-project", client_email: "a@demo-project.iam.gserviceaccount.com", scopes: [] }), "");
});

test("what stays in the project, with the commands that remove it", () => {
	const s = stays(keyless);
	assert.match(s.text, /deletes dine.s key/);
	assert.deepEqual(s.commands, [
		"gcloud projects remove-iam-policy-binding demo-project --member=serviceAccount:dine-a1b2c3@demo-project.iam.gserviceaccount.com --role=roles/artifactregistry.writer",
		"gcloud projects remove-iam-policy-binding demo-project --member=serviceAccount:dine-a1b2c3@demo-project.iam.gserviceaccount.com --role=projects/demo-project/roles/dineRunDeployer_a1b2c3",
		"gcloud iam roles delete dineRunDeployer_a1b2c3 --project=demo-project",
		"gcloud iam service-accounts delete dine-a1b2c3-run@demo-project.iam.gserviceaccount.com --project=demo-project",
		"gcloud iam service-accounts delete dine-a1b2c3@demo-project.iam.gserviceaccount.com --project=demo-project",
		"gcloud iam workload-identity-pools delete dine-a1b2c3 --location=global --project=demo-project",
	]);
});

test("the connection begun on a machine is remembered for Google's return, once", () => {
	const m = new Map<string, string>();
	const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
	rememberGcpFlow(store, "machine-1", "abc");
	assert.equal(gcpFlowFor(store, "machine-1"), "abc");
	assert.equal(gcpFlowFor(store, "machine-2"), null);
	forgetGcpFlow(store, "machine-1");
	assert.equal(gcpFlowFor(store, "machine-1"), null);
});
