// What the Credentials page and New agent's Access list say about AWS,
// Google Cloud and Azure accounts, and the requests that add one. The
// secret goes to the machine once and is never shown or sent back.

import type { CloudSpec, Request, Response } from "./types.ts";

/** The provider as people name it. */
export const CLOUD_NAME: Record<CloudSpec["provider"], string> = { aws: "AWS", gcp: "Google Cloud", azure: "Azure" };

/** What a sandbox given the account holds. */
export const CLOUD_SEES: Record<CloudSpec["provider"], string> = {
	aws: "Placeholders only; dine signs each request outside the sandbox",
	gcp: "Placeholders only; dine mints short-lived tokens outside the sandbox",
	azure: "Placeholders only; dine mints short-lived tokens outside the sandbox",
};

/** What does not work through dine, as the sandbox never holds the secret. */
export const CLOUD_UNSUPPORTED: Record<CloudSpec["provider"], string> = {
	aws: "Presigned URLs made in the sandbox, SigV4a, chunk-signed S3 uploads",
	gcp: "Identity tokens, signed URLs",
	azure: "Storage account keys and SAS",
};

/** The 12-digit account in an ARN (`arn:aws:iam::123456789012:role/x`). */
const arnAccount = (arn: string) => {
	const a = arn.startsWith("arn:") ? arn.split(":")[4] : undefined;
	return a && /^\d{12}$/.test(a) ? a : null;
};

/** An identifier (access key id, client id, fingerprint) as the app may show it: its last 4 characters. */
export const masked = (id: string) => `…${id.slice(-4)}`;

/** The managed policies Connect AWS asks the stack's role for: read-only, power user, or the ARNs typed one per line. */
export function awsPolicies(choice: "read" | "power" | "custom", custom: string): string[] {
	if (choice === "read") return ["arn:aws:iam::aws:policy/ReadOnlyAccess"];
	if (choice === "power") return ["arn:aws:iam::aws:policy/PowerUserAccess"];
	return custom
		.split(/\s+/)
		.map((x) => x.trim())
		.filter(Boolean);
}

/** How an account reached through IAM Roles Anywhere gets its sessions; null for one kept with a key. */
export function rolesAnywhereLine(s: CloudSpec): string | null {
	if (s.provider !== "aws" || !s.roles_anywhere) return null;
	const end = new Date(s.roles_anywhere.expires * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
	// Its region is only where dine's sign-in lives: agents use every region.
	return `All regions · no access key · certificate valid until ${end}`;
}

/** The account, as dine names it: the AWS account (else its key, masked), the GCP project, the Azure subscription (else tenant). */
export function cloudAccount(s: CloudSpec): string {
	if (s.provider === "aws") return (s.role_arn && arnAccount(s.role_arn)) || `key ${masked(s.access_key_id)}`;
	if (s.provider === "gcp") return s.project_id;
	return s.subscription_id ?? s.tenant_id;
}

/** "AWS acme-dev": the provider and the name its person gave the account, never a key or client id. */
export function cloudTitle(s: CloudSpec, name: string): string {
	return `${CLOUD_NAME[s.provider]} ${name}`;
}

const list = (l: string[], one: string, many: string, none: string) => (l.length === 0 ? none : `${l.length === 1 ? one : many} ${l.join(", ")}`);

/** The host of a resource address, as people name it. */
const host = (url: string) => {
	try {
		return new URL(url).host || url;
	} catch {
		return url;
	}
};

/** What agents may do with the account, in one short line. */
export function cloudLimits(s: CloudSpec): string {
	if (s.provider === "aws") return [list(s.services, "Service", "Services", "Any service"), list(s.regions, "Region", "Regions", "Any region"), s.session_policy ? "Session policy" : null].filter(Boolean).join(" · ");
	if (s.provider === "gcp") return list(s.scopes.map((x) => x.replace("https://www.googleapis.com/auth/", "")), "Scope", "Scopes", "Scope cloud-platform");
	return s.resources.length === 0 ? "Azure Resource Manager only" : `Tokens for ${s.resources.map(host).join(", ")}`;
}

/** The project and service account a GCP JSON key names, read in the browser before it is stored; or why it is not one dine takes. */
export function gcpKey(text: string): { project_id: string; client_email: string; problem?: undefined } | { problem: string } {
	if (!text.trim()) return { problem: "Choose the key file, or paste it" };
	let key: unknown;
	try {
		key = JSON.parse(text);
	} catch {
		return { problem: "That is not a JSON key file" };
	}
	const k = (key && typeof key === "object" ? key : {}) as Record<string, unknown>;
	if (k.type !== "service_account") return { problem: `That is ${k.type === "authorized_user" ? "a person's sign-in (authorized_user), not a service account key" : "not a service account key"}. Make a key for a service account in IAM > Service accounts > Keys.` };
	if (typeof k.private_key !== "string") return { problem: "The key file has no private key" };
	if (typeof k.project_id !== "string" || !k.project_id || typeof k.client_email !== "string" || !k.client_email) return { problem: "The key file names no project or service account" };
	return { project_id: k.project_id, client_email: k.client_email };
}

type CloudAdd = Extract<Request, { op: "cloud_add" }>;
type Added = { request?: CloudAdd; problem?: string };

/** Words typed as a list (commas or spaces), each once. */
const words = (text: string) => [...new Set(text.split(/[\s,]+/).filter(Boolean))];

const NAME = /^[a-z0-9-]{1,64}$/;
const GUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** The request's name, when one is typed: dine keeps names lowercase. */
const named = (name: string) => (name.trim() ? { name: name.trim().toLowerCase() } : {});

export interface AwsForm {
	name: string;
	accessKeyId: string;
	secret: string;
	roleArn: string;
	externalId: string;
	sessionPolicy: string;
	services: string;
	regions: string;
}

/** The request that adds an AWS account, or why it cannot be sent yet. Checks what dined checks, to say so before the secret leaves the page. */
export function awsAddRequest(f: AwsForm): Added {
	const access_key_id = f.accessKeyId.trim();
	if (!access_key_id) return { problem: "Enter the access key id" };
	if (!/^[A-Za-z0-9]{16,128}$/.test(access_key_id)) return { problem: `${access_key_id} is not an AWS access key id` };
	if (!f.secret.trim()) return { problem: "Paste the secret access key" };
	const role_arn = f.roleArn.trim();
	if (role_arn && (!arnAccount(role_arn) || !role_arn.includes(":role/") || /\s/.test(role_arn))) return { problem: `${role_arn} is not a role ARN (arn:aws:iam::123456789012:role/name)` };
	const session_policy = f.sessionPolicy.trim();
	if (session_policy) {
		try {
			JSON.parse(session_policy);
		} catch {
			return { problem: "The session policy is not JSON" };
		}
	}
	const services = words(f.services);
	const regions = words(f.regions);
	const bad = [...services, ...regions].find((w) => !NAME.test(w));
	if (bad) return { problem: `${bad} is not a service or region name: lowercase letters, digits and -` };
	const external_id = f.externalId.trim();
	return {
		request: {
			op: "cloud_add",
			...named(f.name),
			spec: { provider: "aws", access_key_id, ...(role_arn ? { role_arn } : {}), ...(external_id ? { external_id } : {}), ...(session_policy ? { session_policy } : {}), services, regions },
			secret: f.secret.trim(),
		},
	};
}

/** The request that adds a GCP service account from its JSON key, or why it cannot be sent yet. */
export function gcpAddRequest(f: { name: string; key: string }): Added {
	const k = gcpKey(f.key);
	if (k.problem !== undefined) return { problem: k.problem };
	return { request: { op: "cloud_add", ...named(f.name), spec: { provider: "gcp", project_id: k.project_id, client_email: k.client_email, scopes: [] }, secret: f.key } };
}

export interface AzureForm {
	name: string;
	tenantId: string;
	clientId: string;
	secret: string;
	subscriptionId: string;
	resources: string;
}

/** The request that adds an Azure service principal, or why it cannot be sent yet. */
export function azureAddRequest(f: AzureForm): Added {
	const tenant_id = f.tenantId.trim();
	const client_id = f.clientId.trim();
	const subscription_id = f.subscriptionId.trim();
	if (!tenant_id) return { problem: "Enter the tenant id" };
	if (!client_id) return { problem: "Enter the client id" };
	const bad = [tenant_id, client_id, subscription_id].find((id) => id && !GUID.test(id));
	if (bad) return { problem: `${bad} is not an Azure id (a GUID)` };
	if (!f.secret.trim()) return { problem: "Paste the client secret" };
	const resources = words(f.resources);
	const r = resources.find((x) => !x.startsWith("https://"));
	if (r) return { problem: `${r} is not an Azure resource address (https://...)` };
	return {
		request: { op: "cloud_add", ...named(f.name), spec: { provider: "azure", tenant_id, client_id, ...(subscription_id ? { subscription_id } : {}), resources }, secret: f.secret.trim() },
	};
}

/** Where Connect AWS goes on: the page to open and, where the fleet hosts no template, the file to upload there. */
export function awsFlow(r: Response): { id: string; url: string; upload?: { name: string; text: string } } | null {
	if (r.result === "aws_connect_start") return { id: r.id, url: r.url };
	if (r.result === "aws_connect_upload") return { id: r.id, url: r.console_url, upload: { name: "dine-aws.yaml", text: r.template } };
	return null;
}
