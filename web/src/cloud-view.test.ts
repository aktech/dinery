import { test } from "node:test";
import assert from "node:assert/strict";
import { awsAddRequest, awsFlow, awsPolicies, rolesAnywhereLine, azureAddRequest, cloudAccount, cloudLimits, cloudTitle, gcpAddRequest, gcpKey, masked } from "./cloud-view.ts";
import type { CloudSpec } from "./types.ts";

const aws = (o: Partial<Extract<CloudSpec, { provider: "aws" }>> = {}): CloudSpec => ({ provider: "aws", access_key_id: "AKIAIOSFODNN7EXAMPLE", services: [], regions: [], ...o });
const gcp = (scopes: string[] = []): CloudSpec => ({ provider: "gcp", project_id: "demo-project", client_email: "agents@demo-project.iam.gserviceaccount.com", scopes });
const azure = (o: Partial<Extract<CloudSpec, { provider: "azure" }>> = {}): CloudSpec => ({ provider: "azure", tenant_id: "00000000-0000-0000-0000-000000000001", client_id: "00000000-0000-0000-0000-000000000002", resources: [], ...o });

test("an identifier shows only its last 4 characters", () => {
	assert.equal(masked("AKIAIOSFODNN7EXAMPLE"), "…MPLE");
	assert.equal(masked("abc"), "…abc");
});

test("an account is the AWS account of its role, else its key masked to the last 4; the GCP project; the Azure subscription, else tenant", () => {
	assert.equal(cloudAccount(aws({ role_arn: "arn:aws:iam::123456789012:role/agents" })), "123456789012");
	assert.equal(cloudAccount(aws({ role_arn: "not an arn" })), "key …MPLE");
	assert.equal(cloudAccount(aws()), "key …MPLE");
	assert.equal(cloudAccount(gcp()), "demo-project");
	assert.equal(cloudAccount(azure({ subscription_id: "00000000-0000-0000-0000-000000000003" })), "00000000-0000-0000-0000-000000000003");
	assert.equal(cloudAccount(azure()), "00000000-0000-0000-0000-000000000001");
});

test("an account is called by its provider and the name its person gave it, never its key", () => {
	assert.equal(cloudTitle(aws(), "acme-dev"), "AWS acme-dev");
	assert.equal(cloudTitle(gcp(), "analytics"), "Google Cloud analytics");
	assert.equal(cloudTitle(azure(), "azure-prod"), "Azure azure-prod");
});

test("what an account allows reads as words", () => {
	assert.equal(cloudLimits(aws()), "Any service · Any region");
	assert.equal(cloudLimits(aws({ services: ["s3"], regions: ["eu-west-1", "us-east-1"] })), "Service s3 · Regions eu-west-1, us-east-1");
	assert.equal(cloudLimits(aws({ services: ["s3", "ec2"], session_policy: "{}" })), "Services s3, ec2 · Any region · Session policy");
	assert.equal(cloudLimits(gcp()), "Scope cloud-platform");
	assert.equal(cloudLimits(gcp(["https://www.googleapis.com/auth/devstorage.read_only", "https://www.googleapis.com/auth/bigquery.readonly"])), "Scopes devstorage.read_only, bigquery.readonly");
	assert.equal(cloudLimits(azure()), "Azure Resource Manager only");
	assert.equal(cloudLimits(azure({ resources: ["https://storage.azure.com/"] })), "Tokens for storage.azure.com");
});

test("a GCP key file is read for its project and service account, and a user's sign-in is refused", () => {
	const key = { type: "service_account", project_id: "demo-project", client_email: "agents@demo-project.iam.gserviceaccount.com", private_key: "placeholder" };
	assert.deepEqual(gcpKey(JSON.stringify(key)), { project_id: "demo-project", client_email: "agents@demo-project.iam.gserviceaccount.com" });
	assert.equal(gcpKey(" ").problem, "Choose the key file, or paste it");
	assert.equal(gcpKey("{ not json").problem, "That is not a JSON key file");
	assert.equal(gcpKey(JSON.stringify({ type: "authorized_user", client_id: "x" })).problem, "That is a person's sign-in (authorized_user), not a service account key. Make a key for a service account in IAM > Service accounts > Keys.");
	assert.equal(gcpKey(JSON.stringify({ ...key, private_key: undefined })).problem, "The key file has no private key");
	assert.equal(gcpKey(JSON.stringify({ ...key, project_id: "" })).problem, "The key file names no project or service account");
});

const awsForm = { name: "", accessKeyId: " AKIAEXAMPLEEXAMPLE ", secret: "secret-placeholder-0000", roleArn: "", externalId: "", sessionPolicy: "", services: "", regions: "" };

test("adding an AWS account sends the key id, the secret once, and only the limits filled in", () => {
	assert.deepEqual(awsAddRequest(awsForm), { request: { op: "cloud_add", spec: { provider: "aws", access_key_id: "AKIAEXAMPLEEXAMPLE", services: [], regions: [] }, secret: "secret-placeholder-0000" } });
	const full = awsAddRequest({ ...awsForm, name: "AWS-Prod", roleArn: " arn:aws:iam::123456789012:role/agents ", externalId: "ext-1", sessionPolicy: '{"Version":"2012-10-17"}', services: "s3, ec2 s3", regions: "eu-west-1" });
	assert.deepEqual(full.request, {
		op: "cloud_add",
		name: "aws-prod",
		spec: { provider: "aws", access_key_id: "AKIAEXAMPLEEXAMPLE", role_arn: "arn:aws:iam::123456789012:role/agents", external_id: "ext-1", session_policy: '{"Version":"2012-10-17"}', services: ["s3", "ec2"], regions: ["eu-west-1"] },
		secret: "secret-placeholder-0000",
	});
	assert.equal(awsAddRequest({ ...awsForm, accessKeyId: "" }).problem, "Enter the access key id");
	assert.equal(awsAddRequest({ ...awsForm, accessKeyId: "not a key" }).problem, "not a key is not an AWS access key id");
	assert.equal(awsAddRequest({ ...awsForm, secret: " " }).problem, "Paste the secret access key");
	assert.equal(awsAddRequest({ ...awsForm, roleArn: "arn:aws:iam::12:role/x" }).problem, "arn:aws:iam::12:role/x is not a role ARN (arn:aws:iam::123456789012:role/name)");
	assert.equal(awsAddRequest({ ...awsForm, sessionPolicy: "{" }).problem, "The session policy is not JSON");
	assert.equal(awsAddRequest({ ...awsForm, services: "S3" }).problem, "S3 is not a service or region name: lowercase letters, digits and -");
});

test("adding a GCP service account sends its key file, which names the project", () => {
	const key = JSON.stringify({ type: "service_account", project_id: "demo-project", client_email: "agents@demo-project.iam.gserviceaccount.com", private_key: "placeholder" });
	assert.deepEqual(gcpAddRequest({ name: "", key }), { request: { op: "cloud_add", spec: { provider: "gcp", project_id: "demo-project", client_email: "agents@demo-project.iam.gserviceaccount.com", scopes: [] }, secret: key } });
	assert.equal(gcpAddRequest({ name: "", key: "{}" }).problem, "That is not a service account key. Make a key for a service account in IAM > Service accounts > Keys.");
});

const azureForm = { name: "", tenantId: "00000000-0000-0000-0000-000000000001", clientId: " 00000000-0000-0000-0000-000000000002", secret: "secret-placeholder", subscriptionId: "", resources: "" };

test("adding an Azure service principal sends its ids, the secret once, and the resources it may get tokens for", () => {
	assert.deepEqual(azureAddRequest(azureForm), { request: { op: "cloud_add", spec: { provider: "azure", tenant_id: "00000000-0000-0000-0000-000000000001", client_id: "00000000-0000-0000-0000-000000000002", resources: [] }, secret: "secret-placeholder" } });
	assert.deepEqual(azureAddRequest({ ...azureForm, subscriptionId: "00000000-0000-0000-0000-000000000003", resources: "https://storage.azure.com/" }).request?.spec, {
		provider: "azure",
		tenant_id: "00000000-0000-0000-0000-000000000001",
		client_id: "00000000-0000-0000-0000-000000000002",
		subscription_id: "00000000-0000-0000-0000-000000000003",
		resources: ["https://storage.azure.com/"],
	});
	assert.equal(azureAddRequest({ ...azureForm, tenantId: "" }).problem, "Enter the tenant id");
	assert.equal(azureAddRequest({ ...azureForm, clientId: "abc" }).problem, "abc is not an Azure id (a GUID)");
	assert.equal(azureAddRequest({ ...azureForm, secret: "" }).problem, "Paste the client secret");
	assert.equal(azureAddRequest({ ...azureForm, resources: "storage.azure.com" }).problem, "storage.azure.com is not an Azure resource address (https://...)");
});

test("Connect AWS asks for the managed policies picked: read-only by default, or the ARNs typed, one per line", () => {
	assert.deepEqual(awsPolicies("read", ""), ["arn:aws:iam::aws:policy/ReadOnlyAccess"]);
	assert.deepEqual(awsPolicies("power", ""), ["arn:aws:iam::aws:policy/PowerUserAccess"]);
	assert.deepEqual(awsPolicies("custom", " arn:aws:iam::123456789012:policy/agents \n\narn:aws:iam::aws:policy/AmazonS3ReadOnlyAccess"), ["arn:aws:iam::123456789012:policy/agents", "arn:aws:iam::aws:policy/AmazonS3ReadOnlyAccess"]);
	assert.deepEqual(awsPolicies("custom", "  "), []);
});

test("Connect AWS opens the quick-create link, or on a fleet that hosts no template the Create stack page with the template to upload", () => {
	assert.deepEqual(awsFlow({ result: "aws_connect_start", id: "a1", url: "https://eu-west-1.console.aws.amazon.com/cloudformation/home#/stacks/quickcreate?stackName=dine-1" }), { id: "a1", url: "https://eu-west-1.console.aws.amazon.com/cloudformation/home#/stacks/quickcreate?stackName=dine-1" });
	assert.deepEqual(awsFlow({ result: "aws_connect_upload", id: "a2", template: "Parameters: {}", console_url: "https://eu-west-1.console.aws.amazon.com/cloudformation/home?region=eu-west-1#/stacks/create" }), {
		id: "a2",
		url: "https://eu-west-1.console.aws.amazon.com/cloudformation/home?region=eu-west-1#/stacks/create",
		upload: { name: "dine-aws.yaml", text: "Parameters: {}" },
	});
	assert.equal(awsFlow({ result: "ok" }), null);
});

test("an account reached through IAM Roles Anywhere reaches every region, whatever region its sign-in lives in, with no key, until its certificate ends", () => {
	const s: CloudSpec = { provider: "aws", access_key_id: "", role_arn: "arn:aws:iam::123456789012:role/dine", services: [], regions: [], roles_anywhere: { region: "eu-west-1", trust_anchor_arn: "arn:aws:rolesanywhere:eu-west-1:123456789012:trust-anchor/t", profile_arn: "arn:aws:rolesanywhere:eu-west-1:123456789012:profile/p", expires: Date.UTC(2036, 10, 25) / 1000 } };
	assert.equal(cloudAccount(s), "123456789012");
	assert.equal(rolesAnywhereLine(s), "All regions · no access key · certificate valid until 25 Nov 2036");
	assert.equal(rolesAnywhereLine({ provider: "aws", access_key_id: "AKIAEXAMPLE0000", services: [], regions: [] }), null);
});
