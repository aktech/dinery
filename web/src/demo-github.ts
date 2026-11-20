// The GitHub section in the demo: what the first online machine's stored
// token would see, for placeholder accounts and repositories.
// &github=none: no machine holds a GitHub token. &github=two: a second account.

import type { GhAccount, GhItem, GhPull, Request, Response } from "./types";

// Read once: the app drops the query from the address as it opens.
const MODE = typeof location === "undefined" ? null : new URLSearchParams(location.search).get("github");

const AV = (n: number) => `https://avatars.githubusercontent.com/u/${n}?v=4`;
const ago = (min: number) => new Date(Date.now() - min * 60_000).toISOString().replace(/\.\d+Z$/, "Z");

function item(repo: string, number: number, title: string, more: Partial<GhItem> = {}): GhItem {
	return { kind: "pull", repo, number, title, url: `https://github.com/${repo}/pull/${number}`, author: "octocat", avatar: AV(9919), updated: ago(30), draft: false, checks: "pass", review: "none", mergeable: "mergeable", head: { repo, branch: `octocat/${number}` }, fresh: false, new_comments: 0, ...more };
}

function feed(): GhAccount[] {
	const retry = item("acme/api-server", 142, "Retry failed uploads with backoff", { updated: ago(12), checks: "fail", review: "changes_requested", reasons: ["changes_requested", "checks_failing", "new_comments"], fresh: true, new_comments: 2 });
	const flaky = item("acme/web", 88, "Fix the flaky checkout test", { updated: ago(4), checks: "pending", head: { repo: "acme/web", branch: "fix/flaky-checkout" } });
	const review = item("acme/web", 91, "Cache product thumbnails at the edge", { author: "hubot", updated: ago(40), checks: "pass", review: "required", reasons: ["review_requested"], fresh: true });
	const old = item("acme/docs", 17, "Document the 0.2 install flags", { author: "monalisa", updated: ago(60 * 26), review: "required", reasons: ["review_requested"] });
	const mention = item("acme/api-server", 151, "Uploads hang on slow links", { kind: "issue", url: "https://github.com/acme/api-server/issues/151", author: "monalisa", updated: ago(90), checks: "none", head: undefined, reasons: ["mentioned"], fresh: true });
	const conflict = item("octocat/dotfiles", 3, "Use fish as the login shell", { avatar: AV(583231), updated: ago(60 * 5), mergeable: "conflicting", reasons: ["conflicts"] });
	const draft = item("acme/web", 79, "Dark mode for the order history", { updated: ago(60 * 50), draft: true, checks: "fail" });
	const approved = item("acme/cli", 12, "Rename the config flags to kebab case", { updated: ago(60 * 3), review: "approved", head: { repo: "acme/cli", branch: "kebab-flags" } });
	const mine: GhAccount = { credential: "github", name: "github", login: "octocat", avatar: AV(583231), needs: [retry, mention, review, conflict, old], mine: [flaky, retry, approved, conflict, draft], agents: [flaky], fetched_ms: Date.now() - 20_000 };
	const work: GhAccount = { credential: "github-work", name: "github-work", login: "octocat-work", avatar: AV(9919), needs: [], mine: [item("acme/infra", 7, "Pin the runner image by digest", { updated: ago(200) })], agents: [], fetched_ms: Date.now() - 20_000 };
	return MODE === "two" ? [mine, work] : [mine];
}

function pull(repo: string, number: number): GhPull | null {
	const it = feed().flatMap((a) => [...a.needs, ...a.mine]).find((i) => i.repo === repo && i.number === number && i.kind === "pull");
	if (!it) return null;
	return {
		item: { ...it, fresh: false },
		state: "open",
		body: "Uploads that fail now retry **three times** with exponential backoff.\n\n- Retries only on 5xx and timeouts\n- Gives up after 30 s\n\n```rust\nlet delay = base * 2u32.pow(attempt);\n```",
		base: "main",
		additions: 120,
		deletions: 8,
		changed_files: 4,
		checks: [
			{ name: "test (ubuntu-latest)", state: it.checks === "fail" ? "fail" : "pass", url: `https://github.com/${repo}/actions/runs/1` },
			{ name: "e2e", state: it.checks === "pending" ? "pending" : "pass", url: "" },
			{ name: "lint", state: "pass", url: `https://github.com/${repo}/actions/runs/2` },
			{ name: "docs", state: "none", url: "" },
		],
		reviews: it.review === "changes_requested" ? [{ author: "hubot", state: "changes_requested", body: "The backoff needs a cap, or a long outage keeps uploads waiting forever.", at: ago(50) }] : [],
		threads: it.review === "changes_requested"
			? [
					{ path: "src/upload.rs", line: 42, resolved: false, outdated: false, comments: [{ author: "hubot", body: "Use `saturating_mul` here: `2u32.pow(attempt)` overflows after 31 tries.", at: ago(50), url: "" }] },
					{ path: "src/upload.rs", line: 77, resolved: false, outdated: false, comments: [{ author: "monalisa", body: "Should this log the attempt number?", at: ago(14), url: "" }] },
					{ path: "README.md", line: null, resolved: true, outdated: true, comments: [{ author: "monalisa", body: "Typo: *recieve*.", at: ago(600), url: "" }, { author: "octocat", body: "Fixed.", at: ago(580), url: "" }] },
				]
			: [],
		comments: [{ author: "hubot", body: "CI is red on main too, see #140.", at: ago(12), url: "" }],
		clone_url: `https://github.com/${it.head?.repo ?? repo}`,
	};
}

export function demoGithub(req: Request, first: boolean): Response | null {
	const none = MODE === "none";
	if (req.op === "github_feed") return { result: "github_feed", accounts: none || !first ? [] : feed() };
	if (req.op === "github_pull") {
		const p = pull(req.repo, req.number);
		return p ? { result: "github_pull", pull: p } : { result: "error", message: `${req.repo}#${req.number} is not a pull request GitHub shows this account` };
	}
	return null;
}
