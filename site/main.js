// Light or dark: dark until the visitor picks light with the nav's switch, which is remembered. The
// pictures with a light and a dark version, and the browser's theme colour, follow what is shown.
{
	const root = document.documentElement;
	const system = matchMedia("(prefers-color-scheme: dark)");
	const button = document.querySelector(".theme");
	const shown = () => root.dataset.theme || (system.matches ? "dark" : "light");
	const apply = () => {
		const now = shown();
		root.dataset.shown = now;
		for (const el of document.querySelectorAll('[media*="prefers-color-scheme"], [data-media]')) {
			if (!el.dataset.media) el.dataset.media = el.getAttribute("media");
			const wants = el.dataset.media.includes("dark") ? "dark" : "light";
			el.setAttribute("media", root.dataset.theme ? (wants === now ? "all" : "not all") : el.dataset.media);
		}
		button?.setAttribute("aria-label", now === "dark" ? "Switch to light mode" : "Switch to dark mode");
	};
	button?.addEventListener("click", () => {
		root.dataset.theme = shown() === "dark" ? "light" : "dark";
		try { localStorage.setItem("theme", root.dataset.theme); } catch {}
		apply();
	});
	system.addEventListener("change", apply);
	apply();
}

// Copy buttons: each copies the command shown beside it, and says so to a screen reader.
const status = document.getElementById("copied");
const copyText = async (text) => {
	try {
		await navigator.clipboard.writeText(text);
		return true;
	} catch {
		// No async clipboard (a plain http page): copy through a selected, off-screen field.
		const area = document.createElement("textarea");
		area.value = text;
		area.setAttribute("readonly", "");
		area.className = "sr";
		document.body.append(area);
		area.select();
		const ok = document.execCommand("copy");
		area.remove();
		return ok;
	}
};
for (const box of document.querySelectorAll(".cmd")) {
	const btn = box.querySelector(".copy");
	const code = box.querySelector("code");
	btn.addEventListener("click", async () => {
		if (!(await copyText(code.textContent))) {
			getSelection().selectAllChildren(code);
			status.textContent = "Could not copy. The command is selected: press Ctrl+C or Cmd+C.";
			return;
		}
		btn.classList.add("done");
		btn.setAttribute("aria-label", "Copied");
		status.textContent = "Install command copied.";
		setTimeout(() => {
			btn.classList.remove("done");
			btn.setAttribute("aria-label", "Copy the install command");
			status.textContent = "";
		}, 2000);
	});
}

// The live demo is the hero: when the site carries the web app (app/), it replaces the screenshot at once.
const live = document.getElementById("live");
fetch("app/", { method: "HEAD" })
	.then((r) => {
		if (!r.ok) return;
		const frame = document.createElement("iframe");
		frame.src = "app/?demo=agents";
		frame.title = "The dinery web app, running live with sample data";
		frame.loading = "eager";
		live.classList.add("is-live");
		live.replaceChildren(frame);
	})
	.catch(() => {});

// The feature tour. Each diagram's <g class="sc" data-k> is a scenario; showing one clones it so its animations play again.
const show = (p, k) => {
	const g = p.svg.querySelector(`.sc[data-k="${k}"]`);
	const n = g.cloneNode(true);
	n.classList.add("on");
	g.replaceWith(n);
};
const clear = (p) => p.svg.querySelectorAll(".sc.on").forEach((g) => g.classList.remove("on"));
const later = (p, ms, fn) => p.timers.push(setTimeout(fn, ms));
const cancel = (p) => p.timers.splice(0).forEach(clearTimeout);
const press = (p, act) => p.ctl.querySelectorAll("[aria-pressed]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.act === act)));
const label = (p, act, text) => (p.ctl.querySelector(`[data-act="${act}"]`).textContent = text);
const NS = "http://www.w3.org/2000/svg";
const text = (x, y, s, cls, anchor = "start") => {
	const t = document.createElementNS(NS, "text");
	Object.entries({ x, y, class: cls, "text-anchor": anchor }).forEach(([k, v]) => t.setAttribute(k, v));
	t.textContent = s;
	return t;
};

// Plays one scenario on its own, pressing its button.
const solo = (p, k) => {
	clear(p);
	show(p, k);
	press(p, k);
};

const NET = {
	open: { ok: [1, 1, 1, 0, 1], cap: "The public internet. Addresses on your own network stay closed unless you add them." },
	dev: { ok: [1, 1, 1, 0, 0], cap: "GitHub, package registries and model APIs, nothing else." },
	list: { ok: [1, 1, 0, 1, 0], cap: "Only what you add, here 10.0.0.20, plus the hosts of its credentials." },
	none: { ok: [1, 1, 0, 0, 0], cap: "Nothing but the hosts of its credentials: GitHub and the model API." },
};
const CALLS = [
	["api.github.com", "GitHub", "t0"],
	["s3 · eu-west-1", "AWS", "t1"],
	["billing database", "Postgres", "t2"],
	["new AWS key", "refused", "ref"],
	["git push", "GitHub", "t0"],
	["orders database", "Postgres", "t2"],
	["s3 · us-east-1", "AWS", "t1"],
];
const LIVE = { cpu: 4, mem: 8 }; // the size this sandbox booted with
const CPU = [1, 8];
const MEM = [2, 4, 6, 8, 10, 12, 14, 16];

const tours = {
	sandbox: {
		start(p) {
			press(p, "");
			["net", "lan", "host"].forEach((k, i) => later(p, 900 + i * 500, () => show(p, k)));
		},
		act: solo,
	},
	cred: {
		start(p) {
			press(p, "");
			later(p, 900, () => show(p, "gh"));
			later(p, 2300, () => show(p, "other"));
		},
		act: solo,
	},
	net: {
		mode(p, m) {
			clear(p);
			NET[m].ok.forEach((ok, i) => show(p, `${i}-${ok ? "ok" : "no"}`));
			press(p, m);
			p.ctl.querySelector(".cap").textContent = NET[m].cap;
		},
		start(p) {
			clear(p);
			press(p, "dev");
			p.ctl.querySelector(".cap").textContent = NET.dev.cap;
			later(p, 500, () => this.mode(p, "dev"));
		},
		act(p, m) {
			this.mode(p, m);
		},
	},
	audit: {
		call(p) {
			const [what, who, k] = CALLS[p.n % CALLS.length];
			const mins = 4 + p.n * 2 - (p.n % 3);
			const time = `12:${String(mins % 60).padStart(2, "0")}`;
			p.n++;
			clear(p);
			show(p, k);
			later(p, k === "ref" ? 400 : 650, () => {
				p.rows.push([time, what, who]);
				const rows = p.svg.querySelector(".rows");
				rows.replaceChildren();
				p.rows.slice(-4).forEach(([t, w, c], i, all) => {
					const g = document.createElementNS(NS, "g");
					const y = 182 + i * 22;
					g.append(text(22, y, t, "s tn"), text(74, y, w, "l"), text(338, y, c, c === "refused" ? "s red" : "s", "end"));
					if (i === all.length - 1) g.setAttribute("class", "fi");
					rows.append(g);
				});
			});
		},
		start(p) {
			p.n = 0;
			p.rows = [];
			p.svg.querySelector(".rows").replaceChildren();
			for (let i = 0; i < 4; i++) later(p, 900 + i * 450, () => this.call(p));
		},
		act(p) {
			this.call(p);
		},
	},
	term: {
		set(p, closed) {
			p.closed = closed;
			clear(p);
			show(p, closed ? "closed" : "open");
			label(p, "lid", closed ? "Open the laptop" : "Close the laptop");
		},
		start(p) {
			this.set(p, true);
		},
		act(p) {
			this.set(p, !p.closed);
		},
	},
	shell: {
		start(p) {
			clear(p);
			p.n = 1;
			later(p, 500, () => show(p, "c0"));
		},
		act(p) {
			clear(p);
			show(p, `c${p.n++ % 3}`);
		},
	},
	resize: {
		draw(p, mark) {
			const { cpu, mem } = p;
			const over = cpu > LIVE.cpu || mem > LIVE.mem;
			p.svg.querySelectorAll(".core").forEach((c, i) => {
				c.classList.toggle("on", i < Math.min(cpu, LIVE.cpu));
				c.classList.toggle("over", i >= LIVE.cpu && i < cpu);
			});
			const bar = p.svg.querySelector(".memb");
			bar.style.transform = `scaleX(${mem / 16})`;
			bar.classList.toggle("over", mem > LIVE.mem);
			p.svg.querySelector(".now").textContent = `${cpu} CPUs · ${mem} GB`;
			p.ctl.querySelector('[data-o="cpu"]').textContent = cpu;
			p.ctl.querySelector('[data-o="mem"]').textContent = `${mem} GB`;
			p.ctl.querySelector('[data-act="cpu-"]').disabled = cpu <= CPU[0];
			p.ctl.querySelector('[data-act="cpu+"]').disabled = cpu >= CPU[1];
			p.ctl.querySelector('[data-act="mem-"]').disabled = mem <= MEM[0];
			p.ctl.querySelector('[data-act="mem+"]').disabled = mem >= MEM.at(-1);
			if (!mark) return;
			// Each change leaves a mark on the agent's line; the line itself never breaks.
			const marks = p.svg.querySelector(".marks");
			if (marks.children.length >= 7) marks.replaceChildren();
			const x = 40 + marks.children.length * 46;
			const g = document.createElementNS(NS, "g");
			g.setAttribute("class", "pop");
			const c = document.createElementNS(NS, "circle");
			Object.entries({ cx: x, cy: 44, r: 5, fill: "#0d1013", stroke: over ? "#ffb547" : "#eef0f5", "stroke-width": 1.6 }).forEach(([k, v]) => c.setAttribute(k, v));
			g.append(c);
			marks.append(g);
			p.svg.querySelector(".rzcap").replaceChildren(text(180, 72, over ? "not applied: past the size it started with" : "resized live, the agent kept running", over ? "s amb fi" : "s fi", "middle"));
		},
		start(p) {
			p.cpu = 2;
			p.mem = 4;
			p.svg.querySelector(".marks").replaceChildren();
			p.svg.querySelector(".rzcap").replaceChildren();
			this.draw(p, false);
			later(p, 1000, () => {
				p.cpu = 4;
				p.mem = 8;
				this.draw(p, true);
			});
		},
		act(p, a) {
			if (a === "cpu+") p.cpu = Math.min(CPU[1], p.cpu + 1);
			if (a === "cpu-") p.cpu = Math.max(CPU[0], p.cpu - 1);
			const i = MEM.indexOf(p.mem);
			if (a === "mem+") p.mem = MEM[Math.min(MEM.length - 1, i + 1)];
			if (a === "mem-") p.mem = MEM[Math.max(0, i - 1)];
			this.draw(p, true);
		},
	},
	prev: {
		start(p) {
			press(p, "");
			clear(p);
			later(p, 900, () => solo(p, "p0"));
		},
		act: solo,
	},
	notif: {
		ask(p) {
			p.asked = true;
			clear(p);
			show(p, "ask");
			label(p, "ask", "Answer from your phone");
		},
		start(p) {
			clear(p);
			show(p, "idle");
			later(p, 300, () => this.ask(p));
		},
		act(p) {
			if (!p.asked) return this.ask(p);
			p.asked = false;
			clear(p);
			show(p, "answer");
			label(p, "ask", "Ask again");
		},
	},
	pull: {
		start(p) {
			clear(p);
			later(p, 700, () => show(p, "go"));
		},
		act(p) {
			clear(p);
			show(p, "go");
		},
	},
};

const panels = new Map();
for (const el of document.querySelectorAll(".pn")) {
	const p = { el, svg: el.querySelector(".dg"), ctl: el.querySelector(".ctl"), timers: [], tour: tours[el.dataset.d] };
	panels.set(el.id, p);
	p.ctl.addEventListener("click", (e) => {
		const b = e.target.closest("button[data-act]");
		if (!b) return;
		cancel(p);
		p.tour.act(p, b.dataset.act);
	});
}

// Shows a panel and plays it from the start: re-showing it restarts the CSS animations of its fixed parts.
// It slides in from the side of the tab that was picked (dir 1: from the right, -1: from the left).
// A node of a diagram is its name (text.nm): its own group when the group holds just it, else its icon and name.
const nodeParts = (t) => {
	const g = t.parentElement;
	if (g.querySelectorAll(":scope > text.nm, :scope .nm").length === 1 && g.tagName === "g") return [g];
	const icon = t.previousElementSibling?.tagName === "svg" ? t.previousElementSibling : null;
	return icon ? [icon, t] : [t];
};
const nodes = (el) => new Map([...el.querySelectorAll(".dg text.nm")].map((t) => [t.textContent.trim(), nodeParts(t)]));
const box = (parts) => {
	const rs = parts.map((e) => e.getBoundingClientRect());
	const l = Math.min(...rs.map((r) => r.left)), t = Math.min(...rs.map((r) => r.top));
	return { l, t, w: Math.max(...rs.map((r) => r.right)) - l, h: Math.max(...rs.map((r) => r.bottom)) - t };
};
// Shows a panel and plays it. Moving between panels, the nodes both diagrams have (Claude Code, GitHub, ...) glide and
// scale from where they were to where they are now, and the rest fades in; with no node in common it slides in from
// the side of the tab that was picked (dir 1: from the right, -1: from the left).
const open = (p, dir = 0) => {
	const old = [...panels.values()].find((q) => q !== p && !q.el.hidden);
	const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
	const was = new Map();
	if (old && !still) for (const [name, parts] of nodes(old.el)) was.set(name, box(parts));
	for (const q of panels.values()) {
		cancel(q);
		q.el.hidden = true;
	}
	p.el.classList.remove("from-l", "from-r", "morph");
	void p.el.offsetWidth;
	p.el.hidden = false;
	p.tour.start(p);
	const svg = p.el.querySelector(".dg");
	const shared = [...nodes(p.el)].filter(([name]) => was.has(name));
	if (!shared.length || !svg) {
		if (dir) p.el.classList.add(dir > 0 ? "from-r" : "from-l");
		return;
	}
	p.el.classList.add("morph");
	// Screen pixels to the diagram's own units, which CSS transforms on SVG use.
	const k = svg.viewBox.baseVal.width / svg.getBoundingClientRect().width;
	for (const [name, parts] of shared) {
		const a = was.get(name), b = box(parts);
		if (!b.w || !b.h) continue;
		for (const e of parts) {
			const r = e.getBoundingClientRect();
			const sx = a.w / b.w, sy = a.h / b.h;
			// Each part keeps its place within the node while the node moves and scales as one.
			const x = (a.l + (r.left - b.l) * sx - r.left) * k, y = (a.t + (r.top - b.t) * sy - r.top) * k;
			Object.assign(e.style, { animation: "none", transition: "none", transformBox: "fill-box", transformOrigin: "0 0", transform: `translate(${x}px, ${y}px) scale(${sx}, ${sy})` });
			requestAnimationFrame(() => requestAnimationFrame(() => Object.assign(e.style, { transition: "transform .55s var(--out)", transform: "" })));
			e.addEventListener("transitionend", () => Object.assign(e.style, { transition: "", transformBox: "", transformOrigin: "" }), { once: true });
		}
	}
};

const tabs = [...document.querySelectorAll('.tabs [role="tab"]')];
// One pill sits behind the selected tab and glides to the next one picked.
const pill = document.createElement("span");
pill.className = "pill";
pill.setAttribute("aria-hidden", "true");
document.querySelector(".tabs").prepend(pill);
const place = (tab) => {
	pill.style.transform = `translate(${tab.offsetLeft}px, ${tab.offsetTop}px)`;
	pill.style.width = `${tab.offsetWidth}px`;
	pill.style.height = `${tab.offsetHeight}px`;
};
addEventListener("resize", () => {
	pill.classList.add("still");
	place(tabs.find((t) => t.getAttribute("aria-selected") === "true"));
	requestAnimationFrame(() => pill.classList.remove("still"));
});
const select = (tab, focus) => {
	const from = tabs.findIndex((t) => t.getAttribute("aria-selected") === "true");
	const to = tabs.indexOf(tab);
	place(tab);
	for (const t of tabs) {
		const on = t === tab;
		t.setAttribute("aria-selected", String(on));
		t.tabIndex = on ? 0 : -1;
	}
	if (focus) tab.focus();
	open(panels.get(tab.getAttribute("aria-controls")), Math.sign(to - from));
};
tabs.forEach((t, i) => {
	t.addEventListener("click", () => select(t, false));
	t.addEventListener("keydown", (e) => {
		const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
		const to = step ? tabs[(i + step + tabs.length) % tabs.length] : e.key === "Home" ? tabs[0] : e.key === "End" ? tabs.at(-1) : null;
		if (!to) return;
		e.preventDefault();
		select(to, true);
	});
});

// The first panel plays when the tour scrolls into view, not on load where nobody sees it.
const tour = document.querySelector(".tour");
const seen = new IntersectionObserver((entries) => {
	if (!entries.some((e) => e.isIntersecting)) return;
	seen.disconnect();
	select(tabs.find((t) => t.getAttribute("aria-selected") === "true"), false);
}, { threshold: 0.35 });
seen.observe(tour);
pill.classList.add("still");
place(tabs.find((t) => t.getAttribute("aria-selected") === "true"));
requestAnimationFrame(() => pill.classList.remove("still"));

// Keyboard shortcuts for the buttons that show a key: the key presses the button.
// A button out of sight (the phone tour's Play while it plays) has no key.
const keyButton = (e) => {
	if (e.metaKey || e.ctrlKey || e.altKey || e.repeat) return null;
	const b = document.querySelector(`.btn[data-key="${CSS.escape(e.key.toLowerCase())}"]`);
	return b && !b.hidden ? b : null;
};
const pressKey = (e, b) => {
	e.preventDefault();
	b.classList.add("pressed");
	setTimeout(() => { b.classList.remove("pressed"); b.click(); }, 120);
};
document.addEventListener("keydown", (e) => {
	const t = e.target;
	if (t instanceof HTMLElement && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))) return;
	const b = keyButton(e);
	if (b) pressKey(e, b);
});

// In your pocket: three phones, each the real app (app/?demo=agents) in an iPhone frame playing its own short loop. The
// page drives each app as a person would, tapping its controls with a pointer, so what plays is the app itself. A touch,
// a hover or focus on a phone hands that phone over; its loop starts again 8 seconds after the last one. A phone plays
// only while it is in view; with reduced motion they wait for Play. Nothing here scrolls the page.
const phones = [...document.querySelectorAll(".pk-phone[data-tour]")];
const pkPlay = document.getElementById("pk-play");
const pkStill = matchMedia("(prefers-reduced-motion: reduce)");
const PK = { top: 62, bottom: 34, idle: 8000 };
let pkAllowed = !pkStill.matches;

const pkStopped = () => new DOMException("stopped", "AbortError");
const pkSleep = (ms, sig) => new Promise((ok, no) => {
	if (sig.aborted) return no(pkStopped());
	const t = setTimeout(ok, ms);
	sig.addEventListener("abort", () => (clearTimeout(t), no(pkStopped())), { once: true });
});
/** The first thing `find` returns, once it does: checked each frame, for up to `ms`. */
const pkUntil = (find, sig, ms = 9000) => new Promise((ok, no) => {
	const end = performance.now() + ms;
	const look = () => {
		if (sig.aborted) return no(pkStopped());
		let v = null;
		try { v = find(); } catch {}
		if (v) return ok(v);
		if (performance.now() > end) return no(new Error(`the phone tour waited in vain for ${String(find).replace(/\s+/g, " ").slice(0, 120)}`));
		requestAnimationFrame(look);
	};
	look();
});

// All phones at one size: three side by side on a desk, under the window's height; one at a time on a phone.
const pkFit = () => {
	const row = document.querySelector(".pk-row");
	if (!row) return;
	const narrow = matchMedia("(max-width: 760px)").matches;
	const k = narrow ? Math.min(0.8, (innerWidth - 64) / 426, (innerHeight - 120) / 898) : Math.min(0.62, (row.clientWidth - 2 * 44) / (3 * 426), (innerHeight - 160) / 898);
	for (const ph of phones) ph.style.setProperty("--k", Math.max(0.35, k).toFixed(4));
};
pkFit();
addEventListener("resize", pkFit);

/** One phone: its app, the pointer that drives it, and its loop. */
function livePhone(el, tour) {
	const screen = el.querySelector(".pk-screen");
	const cursor = el.querySelector(".pk-cursor");
	let frame = null, ctl = null, inView = false, handed = false, idle = 0, driving = 0;
	const doc = () => frame.contentDocument;
	const shown = (e) => !!e && e.getClientRects().length > 0 && e.getBoundingClientRect().width > 0;
	const label = (b) => b.getAttribute("aria-label") || b.textContent.trim();
	const named = (name, starts) => [...doc().querySelectorAll("button,a,[role=menuitem],[role=option]")].find((b) => shown(b) && (starts ? label(b).startsWith(name) : label(b) === name));
	const row = (text) => [...doc().querySelectorAll("[data-agent]")].find((r) => shown(r) && r.textContent.includes(text));

	// The status bar and home bar take the ink that reads on the app's ground.
	const ink = () => {
		const c = getComputedStyle(doc().body).backgroundColor.match(/\d+/g)?.map(Number) ?? [0, 0, 0];
		screen.classList.toggle("ink-dark", c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11 > 140);
	};
	const away = () => cursor.classList.remove("on", "down");
	// The pointer glides to a point of the screen (in the app's own pixels), presses and lets go.
	const tap = async (target, sig, at) => {
		const r = target.getBoundingClientRect();
		const x = at ? at[0] : r.left + Math.min(r.width / 2, 120);
		const y = at ? at[1] : r.top + r.height / 2;
		cursor.style.setProperty("--x", `${x}px`);
		cursor.style.setProperty("--y", `${y}px`);
		cursor.classList.add("on");
		await pkSleep(pkStill.matches ? 60 : 640, sig);
		cursor.classList.add("down");
		const win = frame.contentWindow;
		const hit = doc().elementFromPoint(x, y) ?? target;
		const o = { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, view: win, button: 0 };
		driving++;
		hit.dispatchEvent(new win.PointerEvent("pointerdown", { ...o, pointerType: "mouse", isPrimary: true }));
		hit.dispatchEvent(new win.MouseEvent("mousedown", o));
		driving--;
		await pkSleep(120, sig);
		driving++;
		hit.dispatchEvent(new win.PointerEvent("pointerup", { ...o, pointerType: "mouse", isPrimary: true }));
		hit.dispatchEvent(new win.MouseEvent("mouseup", o));
		hit.dispatchEvent(new win.MouseEvent("click", o));
		driving--;
		cursor.classList.remove("down");
		await pkSleep(90, sig);
		ink();
	};
	// Keys into the terminal, one at a time, as a keyboard sends them.
	const keys = async (text, sig) => {
		const area = await pkUntil(() => doc().querySelector(".xterm-helper-textarea"), sig);
		for (const ch of text) {
			area.dispatchEvent(new frame.contentWindow.InputEvent("input", { bubbles: true, data: ch, inputType: "insertText" }));
			await pkSleep(ch === " " ? 110 : 70, sig);
		}
	};
	// Letters into a text field, one at a time, as typing does.
	const write = async (field, text, sig) => {
		const win = frame.contentWindow;
		focusField(field);
		const set = Object.getOwnPropertyDescriptor(win[field.tagName === "TEXTAREA" ? "HTMLTextAreaElement" : "HTMLInputElement"].prototype, "value").set;
		for (const ch of text) {
			set.call(field, field.value + ch);
			field.dispatchEvent(new win.InputEvent("input", { bubbles: true, data: ch, inputType: "insertText" }));
			await pkSleep(ch === " " ? 90 : 55, sig);
		}
	};
	// A field takes the keys, as a tap on it does; the visitor's own phone shows no keyboard for it.
	const focusField = (field) => {
		if (field.dataset.tourMode === undefined) field.dataset.tourMode = field.getAttribute("inputmode") ?? "";
		field.setAttribute("inputmode", "none");
		driving++;
		field.focus();
		driving--;
	};
	const takeKeys = async (sig) => focusField(await pkUntil(() => doc().querySelector(".xterm-helper-textarea"), sig));
	// Focus the loop moved into the app comes back to the page, so the page's keys keep working.
	const release = () => {
		driving++;
		try {
			for (const a of doc().querySelectorAll("[data-tour-mode]")) {
				if (a.dataset.tourMode) a.setAttribute("inputmode", a.dataset.tourMode);
				else a.removeAttribute("inputmode");
				delete a.dataset.tourMode;
			}
			doc().activeElement?.blur();
		} catch {}
		if (document.activeElement === frame) {
			el.focus({ preventScroll: true });
			el.blur();
		}
		driving--;
	};
	// The app scrolls inside its own frame only: its focus and scrollIntoView never reach the page.
	const contain = (win) => {
		const focus = win.HTMLElement.prototype.focus;
		win.HTMLElement.prototype.focus = function (o) { return focus.call(this, { ...o, preventScroll: true }); };
		win.Element.prototype.scrollIntoView = function () {
			for (let p = this.parentElement; p; p = p.parentElement) {
				if (p.scrollHeight <= p.clientHeight + 1 || !/(auto|scroll)/.test(getComputedStyle(p).overflowY)) continue;
				const r = this.getBoundingClientRect(), b = p.getBoundingClientRect();
				if (r.top < b.top) p.scrollTop -= b.top - r.top;
				else if (r.bottom > b.bottom) p.scrollTop += Math.min(r.bottom - b.bottom, r.top - b.top);
				return;
			}
		};
	};
	// A fresh app for each loop: the last loop's answers and the visitor's taps are gone.
	const boot = (sig, open) => new Promise((ok, no) => {
		const next = document.createElement("iframe");
		next.title = el.dataset.title;
		next.src = "app/?demo=agents";
		next.addEventListener("load", async () => {
			try {
				const win = next.contentWindow;
				contain(win);
				// Touches inside the app reach its own window, not this page; the loop's own taps are not trusted ones.
				for (const ev of ["pointerdown", "pointermove", "wheel", "touchstart"]) win.addEventListener(ev, (e) => e.isTrusted && hand(), { passive: true, capture: true });
				// The loop moves keyboard focus into this phone while it types; until the visitor takes the phone, the
				// page's keys (Q, G, ...) still press the page's buttons instead of typing into the phone.
				win.addEventListener("keydown", (e) => {
					if (!e.isTrusted) return;
					const b = handed ? null : keyButton(e);
					if (!b) return hand();
					e.stopImmediatePropagation();
					pressKey(e, b);
				}, { capture: true });
				const style = next.contentDocument.createElement("style");
				style.textContent = `:root, :root[style] { --safe-t: ${PK.top}px !important; --safe-b: ${PK.bottom}px !important; --safe-l: 0px !important; --safe-r: 0px !important; }`;
				next.contentDocument.head.append(style);
				const old = frame;
				frame = next;
				await pkUntil(() => doc().querySelector(".app"), sig);
				// Straight to this phone's own screen, before it shows: no phone passes through the agent list.
				// Asked again until it takes: the app may not be listening yet when its first frame is up.
				let asked = 0;
				await pkUntil(() => {
					const there = doc().querySelector(open.ready);
					if (!there && performance.now() - asked > 300) {
						asked = performance.now();
						win.dispatchEvent(new win.CustomEvent("dine:go", { detail: { view: open.view, replace: true } }));
					}
					return there;
				}, sig, 12000);
				await doc().fonts?.ready;
				// Shown only once it has painted: until then the last loop's app stays on screen under it.
				for (let i = 0; i < 3; i++) await new Promise((r) => win.requestAnimationFrame(r));
				await pkSleep(250, sig);
				ink();
				next.classList.add("on");
				el.querySelector(".pk-still")?.remove();
				await pkSleep(460, sig);
				old?.remove();
				ok();
			} catch (e) { no(e); }
		}, { once: true });
		screen.insertBefore(next, screen.querySelector(".pk-bar"));
	});
	const api = { doc, named, row, shown, tap, keys, write, takeKeys, release, away, boot };

	const run = async () => {
		if (ctl || handed || !inView || !pkAllowed || document.hidden) return;
		const c = (ctl = new AbortController());
		while (!c.signal.aborted) {
			try {
				away();
				await boot(c.signal, tour.open);
				await tour.play(api, c.signal);
				release();
			} catch (e) {
				if (c.signal.aborted) break;
				// A step that did not come: start over from a fresh app rather than stand still.
				console.warn(el.dataset.tour, e.message);
				await new Promise((r) => setTimeout(r, 1000));
			}
		}
	};
	const halt = () => {
		ctl?.abort();
		ctl = null;
		away();
	};
	// The visitor's hand: the loop stops where it is, and starts over after 8 idle seconds.
	function hand() {
		if (!frame) return;
		if (!handed) {
			handed = true;
			halt();
		}
		clearTimeout(idle);
		idle = setTimeout(() => {
			handed = false;
			run();
		}, PK.idle);
	}
	for (const ev of ["pointerenter", "pointerdown", "wheel", "focusin", "touchstart"]) el.addEventListener(ev, (e) => e.isTrusted && !driving && hand(), { passive: true });
	new IntersectionObserver(([e]) => {
		inView = e.intersectionRatio >= 0.5;
		if (inView) run();
		else halt();
	}, { threshold: [0, 0.5] }).observe(el.querySelector(".pk-shell"));
	document.addEventListener("visibilitychange", () => (document.hidden ? halt() : run()));
	return { run };
}

// Each phone keeps to its own screens; no two show the same one, and none shows the agent list.
const PK_TOURS = {
	// The fleet: Hosts with each machine's OS, a machine's own page, the menu.
	list: {
		open: { view: { name: "hosts" }, ready: ".host-card" },
		async play(a, sig) {
			await pkSleep(1800, sig);
			await a.tap(await pkUntil(() => [...a.doc().querySelectorAll(".host-card")].find((c) => a.shown(c) && c.textContent.includes("workstation")), sig), sig);
			await pkUntil(() => !a.doc().querySelector(".host-card") && a.doc().body.textContent.includes("Sandbox"), sig);
			a.away();
			await pkSleep(1600, sig);
			const pane = [...a.doc().querySelectorAll("*")].find((e) => e.scrollHeight > e.clientHeight + 40 && /(auto|scroll)/.test(getComputedStyle(e).overflowY) && e.clientHeight > 300) ?? a.doc().scrollingElement;
			pane.scrollTo({ top: pane.scrollHeight, behavior: pkStill.matches ? "auto" : "smooth" });
			await pkSleep(2200, sig);
			pane.scrollTo({ top: 0, behavior: pkStill.matches ? "auto" : "smooth" });
			await pkSleep(900, sig);
			await a.tap(await pkUntil(() => a.named("Open menu"), sig), sig);
			await pkSleep(1500, sig);
			await a.tap(await pkUntil(() => a.named("Hosts", true), sig), sig);
			await pkUntil(() => a.doc().querySelector(".host-card"), sig);
			a.away();
			await pkSleep(1800, sig);
		},
	},
	// One agent's conversation: its question, a reply typed at its input bar, the run going on, its More menu.
	reply: {
		open: { view: { name: "agent", machine: "m-workstation", agent: "a1b2c3d4:0" }, ready: ".xterm-rows" },
		async play(a, sig) {
			const rows = await pkUntil(() => (a.doc().querySelector(".xterm-rows")?.textContent.includes("Run it against staging") ? a.doc().querySelector(".xterm-rows") : null), sig);
			await pkSleep(2200, sig);
			// A tap on the input bar's prompt line.
			const bar = [...rows.children].filter((r) => r.textContent.includes("❯")).at(-1) ?? [...rows.children].filter((r) => r.textContent.trim()).at(-1);
			const r = bar.getBoundingClientRect();
			await a.tap(rows, sig, [70, r.top + r.height / 2]);
			await a.takeKeys(sig);
			await pkSleep(400, sig);
			await a.keys("yes, run it on staging", sig);
			await pkSleep(500, sig);
			const enter = a.doc().querySelector('nav.keys [aria-label="Enter"]');
			if (a.shown(enter)) await a.tap(enter, sig);
			else await a.keys("\r", sig);
			await pkUntil(() => a.doc().querySelector(".xterm-rows")?.textContent.includes("checkout totals match"), sig);
			a.away();
			a.release();
			await pkSleep(2400, sig);
			await a.tap(await pkUntil(() => a.named("More"), sig), sig);
			a.away();
			await pkSleep(2600, sig);
		},
	},
	// Starting work: New agent filled in, the sandbox being set up, then its browser with the app it built.
	build: {
		open: { view: { name: "new" }, ready: "textarea" },
		async play(a, sig) {
			await pkSleep(1000, sig);
			const prompt = await pkUntil(() => [...a.doc().querySelectorAll("textarea")].find(a.shown), sig);
			await a.tap(prompt, sig);
			await a.write(prompt, "Migrate the billing tables to integer cents", sig);
			await pkSleep(500, sig);
			const add = a.named("Add repository", true);
			if (add) await a.tap(add, sig);
			const search = await pkUntil(() => [...a.doc().querySelectorAll("input")].find((i) => a.shown(i) && (i.placeholder || "").startsWith("Search your repositories")), sig);
			await a.tap(search, sig);
			await a.write(search, "api", sig);
			await pkSleep(500, sig);
			await a.tap(await pkUntil(() => { const opts = [...a.doc().querySelectorAll("[role=option]")].filter(a.shown); return opts.find((o) => o.textContent.includes("api-server")) ?? opts[0]; }, sig), sig);
			await pkSleep(700, sig);
			a.release();
			await a.tap(await pkUntil(() => a.named("Start agent", true), sig), sig);
			a.away();
			// Setting up the sandbox, step by step; once the agent is there, its sandbox's browser instead of its terminal.
			const path = await pkUntil(() => (/\/a\/[^/]+\/[^/]+$/.test(a.doc().location.pathname) ? a.doc().location.pathname : null), sig, 20000);
			const [machine, agent] = path.split("/").slice(-2).map(decodeURIComponent);
			const win = a.doc().defaultView;
			win.dispatchEvent(new win.CustomEvent("dine:go", { detail: { view: { name: "browser", machine, agent }, replace: true } }));
			await pkSleep(1200, sig);
			const start = await pkUntil(() => a.named("Start the browser"), sig).catch(() => null);
			if (start) await a.tap(start, sig);
			a.away();
			await pkSleep(3600, sig);
		},
	},
};

const pkPlayers = phones.filter((el) => PK_TOURS[el.dataset.tour]).map((el) => livePhone(el, PK_TOURS[el.dataset.tour]));
if (!pkAllowed && pkPlay && pkPlayers.length) {
	pkPlay.hidden = false;
	pkPlay.addEventListener("click", () => {
		pkAllowed = true;
		pkPlay.hidden = true;
		pkPlayers.forEach((p) => p.run());
	});
}
