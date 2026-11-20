// The command bar end to end, on the demo data (?demo=agents) with the model
// call stubbed (window.dineProposeStub is the model's answer): Ctrl K, a
// sentence, Enter shows the New agent form filled in with the network and
// credentials said plainly, nothing starts until Start, one Enter starts it,
// a page name still jumps to the page, a sentence that matches an agent's
// prompt still proposes, and a fleet of 1500 repositories sends only the few
// the sentence names (&repos=many).
// Usage: node command-bar.mjs <base-url>   (scripts/e2e-command-bar.sh serves web/dist)
import { chromium } from "playwright";

const [base] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const SENTENCE = "start a new agent to triage my inbox, it should only access Google services";
// What a model answers for SENTENCE, with one account that does not exist.
const ANSWER = {
	kind: "start_agent",
	prompt: "Triage my inbox",
	repos: [],
	agent: null,
	model: null,
	credentials: ["google-alice-example-com-gmail-read", "google-mallory"],
	network: { kind: "connector", hosts: [], connector: "google" },
	machine: null,
	delegate: null,
	workflow: null,
	page: null,
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const ctx = await browser.newContext({ viewport: { width: 1280, height: 860 } });
await ctx.addInitScript((answer) => {
	window.dineProposeStub = answer;
}, ANSWER);
const p = await ctx.newPage();
p.on("pageerror", (e) => check(false, `page error: ${e.message}`));
await p.goto(`${base}/?demo=agents&repos=many`);
await p.locator(".app").waitFor();

const field = p.getByRole("combobox", { name: /^Search/ });
await p.keyboard.press("Control+k");
await field.waitFor();
await field.fill(SENTENCE);
const chosenKey = () => p.locator("#pal-list [role=option][aria-selected=true]").getAttribute("data-key");
check((await chosenKey()) === "ask", `a sentence chooses "Set it up", chose ${await chosenKey()}`);

// The words of an agent's prompt find that agent, but the sentence still proposes.
await field.fill("add pagination to every list endpoint");
const listed = await p.locator("#pal-list [role=option]").evaluateAll((els) => els.map((e) => e.dataset.key));
check(listed.some((k) => k.startsWith("agent:")), `the matching agent is listed too: ${listed.join(", ")}`);
check((await chosenKey()) === "ask", `an instruction that matches an agent's prompt still chooses "Set it up", chose ${await chosenKey()}`);
await field.fill(SENTENCE);

await field.press("Enter");
const facts = p.locator(".proposal-facts");
await facts.filter({ hasNotText: "checking the credentials" }).waitFor({ timeout: 5000 }).catch(() => {});
const said = (await facts.textContent().catch(() => "")) ?? "";
const sent = await p.evaluate(() => window.dineProposeSent);
check(!!sent && sent.repos.length <= 25 && JSON.stringify(sent).length < 64 * 1024, `1500 repositories send a catalog dined takes: ${sent?.repos.length} repositories, ${JSON.stringify(sent ?? {}).length} bytes`);
check(said.includes("Can reach: Google APIs only"), `the network is said plainly: ${said}`);
check(/Gets: .*Google · alice@example\.com · Gmail read-only/.test(said), "the Google account is said plainly");
check(!said.includes("bob@example.org"), "the other Google account is not given");
const pill = await facts.locator(".tag-pill").evaluateAll((es) => es.map((e) => `${e.textContent}:${e.dataset.hue}`));
check(pill.length === 1 && /^personal:[1-8]$/.test(pill[0]), `the account's tag shows as its coloured pill: ${pill}`);
if (process.env.SHOTS) await facts.screenshot({ path: `${process.env.SHOTS}/proposal-facts.png` });
check(said.includes("Not found, so left out: credential google-mallory"), "a credential that does not exist is dropped and said");
check((await p.locator(".palette #prompt").inputValue()) === "Triage my inbox", "the prompt is filled in");
for (const name of ["Network", "Access"]) {
	const open = await p.locator(".palette .disclosure-head", { hasText: name }).first().getAttribute("aria-expanded");
	check(open === "true", `the ${name} section a proposal filled is open`);
}
const reach = (await p.locator(".palette .net-reach").textContent()) ?? "";
check(reach.startsWith("Only docs.googleapis.com, gmail.googleapis.com, www.googleapis.com"), `the Network field holds the Google hosts: ${reach}`);

// Nothing starts on its own.
await p.waitForTimeout(1000);
check((await p.getByText("Setting up the sandbox").count()) === 0, "nothing starts before Start");
const focused = await p.evaluate(() => document.activeElement?.textContent ?? "");
check(focused.includes("Start agent"), `Start waits with the focus, focus on "${focused}"`);

// One Enter starts it.
await p.keyboard.press("Enter");
await p.getByText("Setting up the sandbox").waitFor({ timeout: 5000 }).catch(() => {});
check((await p.getByText("Setting up the sandbox").count()) === 1, "one Enter starts the agent");
const access = (await p.locator(".boot-access").textContent().catch(() => "")) ?? "";
check(/Google\s*alice@example\.com/.test(access) && !access.includes("bob@example.org"), `it starts with the Google account only: ${access}`);
await p.waitForURL((u) => u.pathname.startsWith("/a/"), { timeout: 10000 }).catch(() => {});
check(new URL(p.url()).pathname.startsWith("/a/"), `the running agent opens, at ${new URL(p.url()).pathname}`);
await p.waitForTimeout(400);
check((await p.locator(".palette").count()) === 0, "the bar closes once the agent runs");

// A page name is still a search.
await p.keyboard.press("Escape");
await p.keyboard.press("Control+k");
await field.fill("schedules");
check((await p.locator('#pal-list [data-key="ask"]').count()) === 0, "a page name offers no proposal");
await field.press("Enter");
await p.waitForURL((u) => u.pathname === "/schedules", { timeout: 5000 }).catch(() => {});
check(new URL(p.url()).pathname === "/schedules", `a page name still jumps there, at ${new URL(p.url()).pathname}`);

// A repository named in the sentence is found among the 1500.
await p.keyboard.press("Control+k");
await field.fill("start an agent on service-1234 to fix the flaky build");
await field.press("Enter");
await facts.filter({ hasNotText: "checking the credentials" }).waitFor({ timeout: 5000 }).catch(() => {});
const sent2 = await p.evaluate(() => window.dineProposeSent);
check(sent2?.repos?.[0] === "https://github.com/example-org/service-1234", `the named repository is sent first: ${sent2?.repos?.slice(0, 3).join(", ")}`);
await p.keyboard.press("Escape");

// No model: the bar says so and starts nothing.
await p.evaluate(() => {
	delete window.dineProposeStub;
});
await p.keyboard.press("Control+k");
await field.fill(SENTENCE);
await field.press("Enter");
const alert = p.locator(".palette [role=alert]");
await alert.waitFor({ timeout: 5000 }).catch(() => {});
check(((await alert.textContent().catch(() => "")) ?? "").includes("no model to ask"), "without a model the bar says why");

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
