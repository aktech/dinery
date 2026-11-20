// The agent screen on a phone (390 x 844, an iPhone 12 to 15), on the demo data
// (?demo=agents): the terminal takes the screen. The header is one row as tall as the app's other headers
// (Back, the agent's mark, its title over its repo, More), with nothing else in it;
// warnings and ports are one line, never a block; the terminal fits at least 50
// columns; typing goes into the terminal itself, with one small row of keys a
// phone keyboard lacks under it; and a keyboard that opens shrinks the terminal,
// which keeps its last line above the keyboard.
// On a desk (1440 x 900) the same language: one header row (the agent's mark, on the terminal text's left edge, its title with a status dot over
// its repo as owner/name, branch and machine; warnings as a chip; New agent, the bell and More), nothing else above
// the terminal; side panel, files, full screen and dictation are in More.
// One microphone, which dictates text (in the message box on a phone, at the prompt on a desk); no spoken conversation.
// Usage: node agent-screen.mjs <base-url> [screenshot-dir]   (scripts/e2e-agent-screen.sh serves web/dist)
import { chromium } from "playwright";

const [base, shots] = process.argv.slice(2);
const failures = [];
const check = (ok, msg) => {
	if (!ok) failures.push(msg);
	console.log(`${ok ? "ok  " : "FAIL"} ${msg}`);
};

const browser = await chromium.launch(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {});
const go = (p, view) => p.evaluate((v) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: v, replace: false } })), view);
const agent = (id) => ({ name: "agent", machine: "m-workstation", agent: id });
/** The iPhone keyboard with its suggestion row, in points. */
const KEYBOARD = 336;

/** The terminal's grid as drawn: columns and rows, and where it sits. */
const grid = (p) =>
	p.evaluate(() => {
		const host = document.querySelector(".term-host");
		const screen = host.querySelector(".xterm-screen").getBoundingClientRect();
		const measure = host.querySelector(".xterm-char-measure-element");
		const cell = measure.getBoundingClientRect().width / measure.textContent.length;
		const rows = host.querySelector(".xterm-rows").children.length;
		const h = host.getBoundingClientRect();
		const line = screen.height / rows;
		// Rows fully on screen: inside the host's box and above the window's bottom.
		const shown = Math.floor((Math.min(screen.bottom, h.bottom, innerHeight) - Math.max(screen.top, 0)) / line);
		return { cols: Math.round(screen.width / cell), rows, shown, top: Math.round(h.top), bottom: Math.round(h.bottom) };
	});

/** The controls a person can see in the header, by their names. */
const headerControls = (p) =>
	p.evaluate(() =>
		[...document.querySelectorAll(".page-frame.term > .page-bar :is(button, a)")]
			.filter((b) => {
				const r = b.getBoundingClientRect();
				return r.width > 0 && r.height > 0 && getComputedStyle(b).visibility !== "hidden" && !b.closest(".page-crumbs");
			})
			.map((b) => b.getAttribute("aria-label") ?? b.textContent.trim()),
	);

/** The room the header gives its two lines (the title, then repo, branch and machine), and where its left edge and
 * the terminal's text start, in px. */
const headerRoom = (p) =>
	p.evaluate(() => {
		const r = (s) => document.querySelector(s).getBoundingClientRect();
		const bar = r(".page-frame.term > .page-bar");
		const title = r(".page-bar .term-title");
		const sub = r(".page-bar .term-sub");
		return { height: bar.height, above: title.top - bar.top, between: sub.top - title.bottom, below: bar.bottom - sub.bottom, mark: r(".page-bar .kind-tile").left, text: r(".term-host .xterm-screen").left };
	});
/** A header with room to breathe: as tall as the app's other headers (60 px), its lines clear of its edges and of each other. */
const roomy = (where, h, edge) => {
	check(h.height >= 56 && h.height <= 64, `${where}: the header is as tall as the app's other headers, about 60 px (${Math.round(h.height)})`);
	check(h.above >= edge && h.below >= edge, `${where}: ${edge} px or more above the title and below the repo line (${h.above.toFixed(1)}, ${h.below.toFixed(1)})`);
	check(h.between >= 4, `${where}: 4 px or more between the title and the repo line (${h.between.toFixed(1)})`);
};

const open = async (p, id) => {
	await go(p, agent(id));
	await p.locator(".term-host .xterm-rows", { hasText: /\S/ }).first().waitFor({ timeout: 8000 });
	await p.waitForTimeout(800);
};

// ---------- Phone ----------
{
	const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, colorScheme: "dark" });
	const p = await ctx.newPage();
	p.on("pageerror", (e) => check(false, `phone: page error: ${e.message}`));
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	await open(p, "a1b2c3d4:0");

	const g = await grid(p);
	check(g.cols >= 50, `phone: the terminal fits at least 50 columns (${g.cols})`);
	const font = await p.locator(".term-host .xterm-rows").evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
	check(font >= 10, `phone: its text stays legible, 10 px or more (${font.toFixed(1)} px)`);

	const bar = await p.locator(".page-frame.term > .page-bar").boundingBox();
	roomy("phone", await headerRoom(p), 8);
	const controls = await headerControls(p);
	check(controls.length === 2 && /^Back/.test(controls[0]) && /^More/.test(controls[1]), `phone: the header's only controls are Back and More (${controls.join(", ")})`);
	check(await p.locator(".page-bar .kind-tile").isVisible(), "phone: the header shows the agent's mark");
	const sub = await p.locator(".page-bar .term-sub").textContent().catch(() => "");
	check(/api-server/.test(sub), `phone: under the title, the agent's repo (${sub})`);
	check(!(await p.locator(".page-bar .more-dot").isVisible()), "phone: More carries no dot, whatever is unread");
	check(!(await p.locator(".page-bar .glyph, .page-bar .pill, .page-bar .bell-btn, .page-bar .vt-rb").first().isVisible()), "phone: no status, bell or meter in the header");

	// The terminal runs from under the header down to the message bar: one pill, no key row while the terminal does not
	// have the keyboard.
	check(!(await p.locator("nav.keys").isVisible()), "phone: no key row while the terminal does not have the keyboard");
	check(g.top - (bar.y + bar.height) <= 1, `phone: the terminal starts right under the header (${g.top - Math.round(bar.y + bar.height)} px gap)`);
	// The agent's own prompt is the input: no text field under the terminal, only a small pill of round buttons.
	const fields = await p.evaluate(() => [...document.querySelectorAll("input:not([type=file]), textarea, [contenteditable]")].filter((el) => !el.closest(".term-host") && el.getBoundingClientRect().width > 0).length);
	check(fields === 0, `phone: no text field outside the terminal (${fields})`);
	const pill = await p.locator(".action-pill").boundingBox();
	const inPill = await p.locator(".action-pill button").evaluateAll((bs) => bs.map((b) => [b.getAttribute("aria-label"), getComputedStyle(b).borderRadius]));
	check(JSON.stringify(inPill.map((b) => b[0])) === JSON.stringify(["Add files and more", "Dictate"]), `phone: the pill holds + and the microphone (${inPill.map((b) => b[0]).join(", ")})`);
	check(inPill.every((b) => b[1] === "50%"), "phone: its buttons are round");
	check(pill && pill.height <= 48 && pill.width <= 100, `phone: the pill is small (${pill && `${Math.round(pill.width)} x ${Math.round(pill.height)}`})`);
	check(pill && pill.y + pill.height >= 844 - 20, "phone: the pill sits at the bottom");
	check(g.bottom <= pill.y + 1 && pill.y - g.bottom <= 12, `phone: the terminal runs down to the pill (${g.bottom} to ${pill && Math.round(pill.y)})`);
	check(g.shown >= 50, `phone: at least 50 rows show with the keyboard down (${g.shown})`);
	// A tap on the terminal gives it the keyboard: the key pill comes with it.
	await p.locator(".term-host textarea").focus();
	// A field that is there only to take typing (xterm's, offscreen and see-through) draws no caret of its own: iOS
	// draws a focused field's caret even at opacity 0, where it blinks in empty space.
	const carets = await p.evaluate(() =>
		[...document.querySelectorAll("input, textarea, [contenteditable]")]
			.filter((el) => {
				const s = getComputedStyle(el);
				const r = el.getBoundingClientRect();
				return Number(s.opacity) === 0 || r.width < 2 || r.height < 2 || r.right < 0 || r.left > innerWidth;
			})
			.filter((el) => el.type !== "file" && !el.hidden)
			.map((el) => [el.className || el.tagName, getComputedStyle(el).caretColor])
			.filter(([, c]) => c !== "rgba(0, 0, 0, 0)" && c !== "transparent"),
	);
	check(carets.length === 0, `phone: no hidden field shows a caret (${carets.map((c) => c.join(" ")).join("; ")})`);
	const keys = await p.locator("nav.keys").boundingBox();
	check(keys && keys.height <= 44, `phone, typing: a slim key pill, 44 px or less (${keys && Math.round(keys.height)})`);
	for (const k of ["Escape", "Tab", "Control", "Up", "Down", "Left", "Right", "Enter"]) check(await p.locator(`nav.keys [aria-label="${k}"]`).isVisible(), `phone, typing: the key pill has ${k}`);
	check((await p.locator("nav.keys button").count()) === 8, "phone, typing: the key pill has those keys and nothing else");
	await p.evaluate(() => document.activeElement?.blur());
	const mode = await p.locator(".term-host textarea").getAttribute("inputmode");
	check(mode !== "none", `phone: tapping the terminal brings up the keyboard for it (inputmode ${mode})`);
	if (shots) await p.screenshot({ path: `${shots}/phone-agent.png` });

	// Two fingers spreading on the terminal make its text larger, and the size is kept on this device.
	{
		const cdp = await ctx.newCDPSession(p);
		const box = await p.locator(".term-host").boundingBox();
		const cx = box.x + box.width / 2;
		const cy = box.y + box.height / 2;
		const touch = (type, d) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x: cx - d, y: cy, id: 1 }, { x: cx + d, y: cy, id: 2 }] });
		await touch("touchStart", 40);
		for (const d of [50, 60, 70, 80]) await touch("touchMove", d);
		await touch("touchEnd", 0);
		await p.waitForTimeout(400);
		const bigger = await p.locator(".term-host .xterm-rows").evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
		check(bigger >= font * 1.6, `phone: a pinch out makes the text larger (${font.toFixed(1)} to ${bigger.toFixed(1)} px)`);
		const kept = await p.evaluate(() => JSON.parse(localStorage.getItem("dine.terminal.device") ?? "null")?.size);
		check(kept === Math.round(bigger), `phone: the pinched size is kept on this device (${kept})`);
		// Back to the fitted size, for the rest.
		await p.evaluate(() => localStorage.removeItem("dine.terminal.device"));
		await p.goto(`${base}/?demo=agents`);
		await p.locator(".app").waitFor();
		await open(p, "a1b2c3d4:0");
	}

	// More holds what left the header.
	await p.locator(".page-bar [aria-label^='More']").click();
	for (const item of [/^Notifications/, /^CPU and memory/, /^Full screen/]) check(await p.getByRole("menuitem", { name: item }).isVisible(), `phone: More has ${item.source.slice(1)}`);
	check(!(await p.getByRole("menuitem", { name: /Talk to the agent/ }).isVisible()), "phone: no spoken conversation in More");
	if (shots) await p.screenshot({ path: `${shots}/phone-agent-menu.png` });
	await p.getByRole("menuitem", { name: /^Notifications/ }).click();
	check(await p.locator(".bell-panel").isVisible(), "phone: Notifications in More opens the notifications");
	await p.keyboard.press("Escape");

	// + offers adding files.
	const more = () => p.locator(".page-bar [aria-label^='More']").click();
	await p.locator('.action-pill [aria-label="Add files and more"]').click();
	check(await p.locator(".pill-actions [role=menuitem]", { hasText: "Add files" }).isVisible(), "phone: + offers Add files");
	if (shots) await p.screenshot({ path: `${shots}/phone-agent-plus.png` });
	await p.keyboard.press("Escape");

	// Ctrl in the key row: the next letter goes as its control character.
	await p.locator(".term-host textarea").focus();
	await p.locator('nav.keys [aria-label="Control"]').click();
	check((await p.locator('nav.keys [aria-label="Control"]').getAttribute("aria-pressed")) === "true", "phone: Ctrl stays down for the next key");

	// Warnings, the pull request and ports are in More, which carries a dot; nothing sits above the terminal.
	await p.evaluate(() => document.activeElement?.blur());
	await open(p, "c9d0e1f2:0");
	const n = await grid(p);
	const bar2 = await p.locator(".page-frame.term > .page-bar").boundingBox();
	check(n.top - (bar2.y + bar2.height) <= 1, `phone: warnings take no row above the terminal (${Math.round(n.top - (bar2.y + bar2.height))} px)`);
	check(!(await p.locator(".page-bar .more-dot, .menu .menu-attn").first().isVisible()), "phone: no attention dot on More for the warnings");
	if (shots) await p.screenshot({ path: `${shots}/phone-agent-notice.png` });
	await more();
	check(await p.getByRole("menuitem", { name: /^Ports/ }).isVisible(), "phone: More lists the open ports");
	await p.getByRole("menuitem", { name: /^Out of memory/ }).click();
	check(await p.getByRole("button", { name: "More memory" }).isVisible(), "phone: the warning from More shows in full with its action");
	if (shots) await p.screenshot({ path: `${shots}/phone-agent-notice-open.png` });
	await p.locator(".notice-sheet .notice-scrim").click({ position: { x: 10, y: 800 } });

	// The keyboard opens: the layout viewport shrinks as it does in the iOS app; the terminal follows it.
	await p.locator(".term-host textarea").focus();
	await p.setViewportSize({ width: 390, height: 844 - KEYBOARD });
	await p.waitForTimeout(600);
	const k = await grid(p);
	const keys2 = await p.locator("nav.keys").boundingBox();
	check(keys2 && keys2.y + keys2.height <= 844 - KEYBOARD + 1, "phone, keyboard up: the key row sits right above the keyboard");
	check(k.bottom <= keys2.y + 1, "phone, keyboard up: no terminal row hides behind the keys or the keyboard");
	check(k.shown >= 24, `phone, keyboard up: at least 24 rows show (${k.shown})`);
	if (shots) await p.screenshot({ path: `${shots}/phone-agent-keyboard.png` });
	await ctx.close();
}

// ---------- A phone with a notch: the iOS app lays the page under the status bar and the home bar ----------
// Chromium has no notch, so the insets the page reads (--safe-*, from env(safe-area-inset-*)) are set by hand to an
// iPhone 12's: 47 px of status bar, 34 px of home bar.
{
	const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, colorScheme: "dark" });
	const p = await ctx.newPage();
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	await p.addStyleTag({ content: ":root, :root[style] { --safe-t: 47px !important; --safe-b: 34px !important; --safe-l: 0px !important; --safe-r: 0px !important; }" });
	/** Header controls that a status bar 47 px tall covers. */
	const under = () =>
		p.evaluate(() =>
			[...document.querySelectorAll(".page-bar :is(button, a), .page-bar .kind-tile, .page-bar .term-title, .page-bar .page-crumbs")]
				.filter((el) => {
					const r = el.getBoundingClientRect();
					return r.width > 0 && r.height > 0 && r.top < 47;
				})
				.map((el) => el.getAttribute("aria-label") ?? el.className),
		);
	const screens = [
		["the agents list", { name: "list" }],
		["settings", { name: "config", section: "appearance" }],
		["an agent", { name: "agent", machine: "m-workstation", agent: "c9d0e1f2:0" }],
	];
	for (const [name, view] of screens) {
		await go(p, view);
		await p.waitForTimeout(1200);
		const hit = await under();
		check(hit.length === 0, `notch: on ${name}, nothing in the header sits under the status bar (${hit.join(", ")})`);
	}
	const last = await grid(p);
	check(last.bottom <= 844 - 34 + 1, `notch: the terminal's last row stays above the home bar (${last.bottom})`);
	const pill = await p.locator(".action-pill").boundingBox();
	check(pill && pill.y + pill.height <= 844 - 34, `notch: the pill sits above the home bar (${pill && Math.round(pill.y + pill.height)})`);
	if (shots) await p.screenshot({ path: `${shots}/notch-agent.png` });
	await p.locator(".term-host textarea").focus();
	const keys = await p.locator("nav.keys").boundingBox();
	check(keys && keys.y + keys.height <= 844 - 34, `notch: the key pill stays above the home bar (${keys && Math.round(keys.y + keys.height)})`);
	if (shots) await p.screenshot({ path: `${shots}/notch-agent-typing.png` });
	await ctx.close();
}

// ---------- Dictation: the pill records in place (the demo's speech server, Chromium's fake microphone) ----------
{
	const mic = await chromium.launch({ ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}), args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream"] });
	for (const [where, size, extra] of [["phone", { width: 390, height: 844 }, { isMobile: true, hasTouch: true, deviceScaleFactor: 2 }], ["desk", { width: 1440, height: 900 }, {}], ["phone, reduced motion", { width: 390, height: 844 }, { isMobile: true, hasTouch: true, reducedMotion: "reduce" }]]) {
		const ctx = await mic.newContext({ viewport: size, colorScheme: "dark", permissions: ["microphone"], ...extra });
		const p = await ctx.newPage();
		p.on("pageerror", (e) => check(false, `${where}, dictation: page error: ${e.message}`));
		await p.goto(`${base}/?demo=agents&speech=server`);
		await p.locator(".app").waitFor();
		await go(p, agent("a1b2c3d4:0"));
		await p.locator(".action-pill").waitFor();
		await p.locator(".term-host .xterm-rows", { hasText: "No, show me the SQL first" }).waitFor({ timeout: 8000 });
		const labels = () => p.locator(".action-pill > button").evaluateAll((bs) => bs.map((b) => b.getAttribute("aria-label")));
		const screen = () => p.locator(".term-host .xterm-rows").innerText();
		const before = await p.locator(".action-pill").boundingBox();
		await p.locator('.action-pill [aria-label="Dictate"]').click();
		await p.waitForTimeout(250);
		const rec = await p.locator(".action-pill").boundingBox();
		check(JSON.stringify(await labels()) === JSON.stringify(["Cancel recording", "Stop recording", "Send"]), `${where}: the mic turns the pill into Cancel, Stop and Send (${(await labels()).join(", ")})`);
		check(Math.abs(rec.y + rec.height - (before.y + before.height)) <= 2 && (await p.locator('[role="dialog"]').count()) === 0, `${where}: recording happens in the same pill, no new screen or popup`);
		check(/^0:0\d$/.test(await p.locator(".pill-time").innerText()), `${where}: the pill shows the time recorded`);
		const anim = await p.locator(".action-pill.recording > button").first().evaluate((el) => [getComputedStyle(el).animationName, getComputedStyle(el).animationDuration]);
		if (where.includes("reduced")) {
			check(anim[0] === "none", `${where}: the change is instant (${anim.join(" ")})`);
			check(await p.locator(".pill-wave .voice-level").isVisible(), `${where}: a still level bar instead of moving waves`);
		} else {
			check(anim[0] === "pill-morph" && anim[1] === "0.2s", `${where}: the change animates once, in 200 ms (${anim.join(" ")})`);
			await p.waitForTimeout(1200);
			// The waves follow the real microphone (the fake device's tone): something is drawn on the canvas.
			const drawn = await p.locator(".pill-wave canvas").evaluate((c) => {
				const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
				let n = 0;
				for (let i = 3; i < d.length; i += 4) if (d[i] > 0) n++;
				return n;
			});
			check(drawn > 50, `${where}: live waves from the microphone (${drawn} pixels drawn)`);
		}
		if (shots) await p.screenshot({ path: `${shots}/dictate-${where.replace(/\W+/g, "-")}.png` });
		// Stop: what was said is typed at the agent's prompt (the demo terminal echoes it), and the pill is back.
		await p.waitForTimeout(3500);
		await p.locator('[aria-label="Stop recording"]').click();
		// The demo's speech server hears a word each half second: what was heard by now starts so.
		await p.locator(".term-host .xterm-rows", { hasText: "run the tests then" }).waitFor({ timeout: 3000 }).then(
			() => check(true, `${where}: Stop types what was said at the agent's prompt`),
			() => check(false, `${where}: Stop types what was said at the agent's prompt`),
		);
		check(JSON.stringify(await labels()) === JSON.stringify(["Add files and more", "Dictate"]), `${where}: after Stop the pill is + and the microphone again`);
		check(await p.evaluate(() => !!document.activeElement?.closest(".term-host")), `${where}: after Stop the terminal has the keyboard, to edit and press Enter`);
		if (shots) await p.screenshot({ path: `${shots}/dictate-${where.replace(/\W+/g, "-")}-stopped.png` });
		// Cancel: nothing said reaches the prompt.
		const was = await screen();
		await p.locator('.action-pill [aria-label="Dictate"]').click();
		await p.waitForTimeout(2000);
		await p.locator('[aria-label="Cancel recording"]').click();
		await p.waitForTimeout(300);
		check((await screen()) === was && (await labels()).includes("Dictate"), `${where}: Cancel throws the recording away`);
		await ctx.close();
	}
	await mic.close();
}

// ---------- Desk ----------
{
	const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, colorScheme: "dark" });
	const p = await ctx.newPage();
	p.on("pageerror", (e) => check(false, `desk: page error: ${e.message}`));
	await p.goto(`${base}/?demo=agents`);
	await p.locator(".app").waitFor();
	await open(p, "c9d0e1f2:0");
	const font = await p.locator(".term-host .xterm-rows").evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
	check(font >= 13, `desk: the terminal keeps the account's text size (${font.toFixed(1)} px)`);

	const bar = await p.locator(".page-frame.term > .page-bar").boundingBox();
	const room = await headerRoom(p);
	roomy("desk", room, 10);
	check(Math.abs(room.mark - room.text) <= 1, `desk: the header starts on the terminal text's left edge (${room.mark} and ${room.text})`);
	const g = await grid(p);
	check(g.top - (bar.y + bar.height) <= 1, `desk: nothing between the header and the terminal (${g.top - Math.round(bar.y + bar.height)} px)`);
	const controls = (await headerControls(p)).filter((c) => !/warning|ports? open|Copy/i.test(c));
	check(controls.length <= 4, `desk: at most 4 controls always in the header (${controls.join(", ")})`);
	for (const c of [/^New agent/, /^Notifications/, /^More/]) check(controls.some((x) => c.test(x)), `desk: the header keeps ${c.source.slice(1)}`);
	const text = await p.locator(".page-frame.term > .page-bar").innerText();
	check(!/:\/\//.test(text), "desk: the header shows no web address");
	check(/acme\/docs/.test(text) && /workstation/.test(text) && /main/.test(text), `desk: under the title, the repo as owner/name, the branch and the machine (${text.replace(/\s+/g, " ")})`);
	check(await p.locator(".page-bar .term-title .glyph").isVisible(), "desk: the status is a dot beside the title");
	check(!(await p.locator(".page-bar .pill").isVisible()), "desk: no status pill");
	check(await p.locator(".page-bar .term-sub img.user-avatar").first().isVisible(), "desk: the repo's owner shows as its picture, not its initials");
	check(await p.locator(".page-bar .notice-chip").isVisible(), "desk: the warning is a chip in the header");
	if (shots) await p.screenshot({ path: `${shots}/desk-agent.png` });

	await p.locator(".page-bar .notice-chip").click();
	const after = await grid(p);
	check(after.top === g.top && after.rows === g.rows, "desk: opening the warning does not move or resize the terminal");
	check(await p.getByRole("button", { name: "More memory" }).isVisible(), "desk: the opened warning offers its action");
	if (shots) await p.screenshot({ path: `${shots}/desk-agent-notice.png` });
	await p.keyboard.press("Escape");

	await p.locator(".page-bar [aria-label^='More']").click();
	check(!(await p.locator(".menu [role^=menuitem]").filter({ hasText: /Talk to the agent/ }).count()), "desk: no spoken conversation in More");
	check(!(await p.locator(".page-bar .voice-btn, .page-bar .voice-menu-btn").count()), "desk: no voice control or voice chooser in the header");
	check(await p.locator(".action-pill").isVisible() && !(await p.locator(".composer-box").count()), "desk: the same small pill under the terminal, and no text field");
	for (const item of [/^Side panel/, /^Full screen/]) check(await p.locator(".menu [role^=menuitem]").filter({ hasText: item }).first().isVisible(), `desk: More has ${item.source.slice(1)}`);
	if (shots) await p.screenshot({ path: `${shots}/desk-agent-menu.png` });
	await p.keyboard.press("Escape");

	// The side panel's shortcut still works, and its state stays.
	const dock = () => p.locator(".dock").isVisible();
	const was = await dock();
	await p.keyboard.press("Control+.");
	check((await dock()) !== was, "desk: Ctrl+. still shows or hides the side panel");
	await p.keyboard.press("Control+.");
	await ctx.close();
}

await browser.close();
if (failures.length) {
	console.log(`\n${failures.length} failed`);
	process.exit(1);
}
console.log("\nall passed");
