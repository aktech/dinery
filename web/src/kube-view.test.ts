import { test } from "node:test";
import assert from "node:assert/strict";
import { auditLine, kubeAddRequest, kubeHost, kubeLimits, parseNamespaces } from "./kube-view.ts";

const k = (namespaces: string[], read_only: boolean) => ({ context: "prod", server: "https://k8s.example.com:6443/base", auth: "token", namespaces, read_only });

test("a cluster's limits read as words: which namespaces, and whether it only reads", () => {
	assert.equal(kubeLimits(k([], false)), "Every namespace · Can change");
	assert.equal(kubeLimits(k(["web"], true)), "Namespace web · Read-only");
	assert.equal(kubeLimits(k(["web", "jobs"], true)), "Namespaces web, jobs · Read-only");
});

test("the server is named by its host and port", () => {
	assert.equal(kubeHost("https://k8s.example.com:6443/base"), "k8s.example.com:6443");
	assert.equal(kubeHost("https://10.0.0.1"), "10.0.0.1");
	assert.equal(kubeHost("not a url"), "not a url");
});

test("namespaces are typed as a list and checked like Kubernetes does", () => {
	assert.deepEqual(parseNamespaces("web, jobs  web"), { namespaces: ["web", "jobs"] });
	assert.deepEqual(parseNamespaces(""), { namespaces: [] });
	assert.match(parseNamespaces("web, Bad_Name").problem ?? "", /Bad_Name/);
});

test("adding a cluster sends the kubeconfig once, with the context and limits", () => {
	assert.deepEqual(kubeAddRequest({ kubeconfig: "  apiVersion: v1\n", context: " dev ", name: "", namespaces: "web", readOnly: true }), {
		request: { op: "kube_add", kubeconfig: "  apiVersion: v1\n", context: "dev", namespaces: ["web"], read_only: true },
	});
	assert.equal(kubeAddRequest({ kubeconfig: " ", context: "", name: "", namespaces: "", readOnly: false }).problem, "Paste a kubeconfig, or choose its file");
	const named = kubeAddRequest({ kubeconfig: "x", context: "", name: "Prod", namespaces: "", readOnly: false });
	assert.equal(named.request?.name, "prod");
	assert.equal(named.request?.context, undefined);
	assert.match(kubeAddRequest({ kubeconfig: "x", context: "", name: "", namespaces: "a b!", readOnly: false }).problem ?? "", /b!/);
});

test("an audit entry reads as what was asked, of what, and how it ended", () => {
	const e = { at: 1, service: "kubernetes", credential: "kube-prod", action: "list", resource: "pods in dev", path: "/api/v1/namespaces/dev/pods" };
	assert.equal(auditLine({ ...e, status: 200 }), "list pods in dev · 200");
	assert.equal(auditLine({ ...e, refused: "namespace prod is not one this agent may use" }), "list pods in dev · refused: namespace prod is not one this agent may use");
	assert.equal(auditLine(e), "list pods in dev");
});
