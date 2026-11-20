// The screen a page shows once the sign-in session in front of dined is gone.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build } from "esbuild";

const SRC = new URL(".", import.meta.url).pathname;

async function render(): Promise<string> {
	const out = await build({
		stdin: {
			contents: `import { renderToString } from "preact-render-to-string";\nimport { SignedOut } from "./signed-out";\nexport default renderToString(<SignedOut onSignIn={() => {}} />);`,
			resolveDir: SRC,
			loader: "tsx",
		},
		bundle: true,
		write: false,
		format: "esm",
		platform: "node",
		jsx: "automatic",
		jsxImportSource: "preact",
		loader: { ".woff2": "empty", ".woff": "empty", ".css": "empty" },
		logLevel: "silent",
	});
	return (await import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`)).default;
}

test("the signed-out screen says so and offers exactly one way back: sign in", async () => {
	const html = await render();
	assert.match(html, /role="alert"/);
	assert.match(html, /<h1>Signed out, sign in again<\/h1>/);
	const buttons = html.match(/<button\b[^>]*>.*?<\/button>/gs) ?? [];
	assert.equal(buttons.length, 1);
	assert.match(buttons[0], /Sign in/);
});
