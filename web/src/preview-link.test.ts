import assert from "node:assert/strict";
import { test } from "node:test";
import { isPreviewLink } from "./preview-link.ts";

const T = "0123456789abcdef";

test("a home network link to the machine's own gate", () => {
	assert.ok(isPreviewLink(`http://10.0.0.20:41237/__dine/lan?t=${T}`, "k3x9ab2q", 3000));
});

test("a preview domain link to exactly this sandbox port", () => {
	assert.ok(isPreviewLink(`https://3000-k3x9ab2q.preview.example.net/__dine/open?t=${T}`, "k3x9ab2q", 3000));
	assert.ok(isPreviewLink(`https://8080-k3x9ab2q.example.net/__dine/open?t=${T}`, "k3x9ab2q", 8080));
});

test("anything else is refused", () => {
	for (const url of [
		`https://3001-k3x9ab2q.preview.example.net/__dine/open?t=${T}`,
		`https://3000-aaaaaaaa.preview.example.net/__dine/open?t=${T}`,
		`http://3000-k3x9ab2q.preview.example.net/__dine/open?t=${T}`,
		`https://3000-k3x9ab2q.preview.example.net:8443/__dine/open?t=${T}`,
		`https://3000-k3x9ab2q.preview.example.net@evil.example/__dine/open?t=${T}`,
		`https://x.3000-k3x9ab2q.preview.example.net/__dine/open?t=${T}`,
		`https://3000-k3x9ab2q/__dine/open?t=${T}`,
		`https://3000-k3x9ab2q.preview.example.net/__dine/open?t=${T}&next=https://evil.example`,
		`https://3000-k3x9ab2q.preview.example.net/elsewhere?t=${T}`,
		`https://3000-k3x9ab2q.preview.example.net/__dine/open?t=not-hex`,
		`javascript:alert(1)//3000-k3x9ab2q.preview.example.net/__dine/open?t=${T}`,
		`http://evil.example:41237/__dine/lan?t=${T}`,
		"not a url",
	]) {
		assert.equal(isPreviewLink(url, "k3x9ab2q", 3000), false, url);
	}
});
