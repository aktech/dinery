// A live design panel (Tweakpane) for trying fonts, weights, sizes and colours on the real app,
// for the whole page or for one kind of element picked with the mouse.
// Open it with ?tweak in the URL or Alt+Shift+T; choices stay on this device until Reset.

const KEY = "dine-tweak";
const BUNDLED = "Fira Sans (bundled)";

// Only families the app serves itself: the page's policy fetches fonts from nowhere else.
const SELF_HOSTED = ["Fira Code", "Cascadia Code", "JetBrains Mono", "Source Code Pro", "IBM Plex Mono"];
const FONTS = [BUNDLED, "System UI", ...SELF_HOSTED];
const family = (f: string) => (f === BUNDLED ? "" : f === "System UI" ? "system-ui" : f);

const COLOURS = [
	"canvas", "surface", "surface-2", "surface-3", "line", "line-strong",
	"ink", "ink-2", "ink-3", "ink-4",
	"accent", "accent-soft", "action", "action-ink",
	"needs", "needs-mark", "needs-soft", "danger", "danger-soft", "ok", "ok-soft",
];

type Rule = { font: string; size: number; weight: number; lineHeight: number; spacing: number; color: string; background: string };
type State = { font: string; base: number; regular: number; semibold: number; colours: Record<string, string>; rules: Record<string, Rule> };

// The parts of Tweakpane's API used here; its own typings need @tweakpane/core to expose them.
type Folder = {
	element: HTMLElement;
	addFolder(o: { title: string; expanded?: boolean }): Folder;
	addBinding(target: object, key: string, opts?: object): { on(ev: "change", fn: (e: { value: unknown }) => void): unknown };
	addButton(o: { title: string }): { on(ev: "click", fn: () => void): unknown };
	dispose(): void;
};

const root = document.documentElement;

function read(): Partial<State> {
	try {
		return JSON.parse(localStorage.getItem(KEY) ?? "{}");
	} catch {
		return {};
	}
}

function save(s: State) {
	try {
		localStorage.setItem(KEY, JSON.stringify(s));
	} catch {}
}

const stack = (name: string) => `"${family(name)}", system-ui, sans-serif`;

function ruleCss(sel: string, r: Rule): string {
	const d = [
		r.font !== BUNDLED ? `font-family: ${stack(r.font)};` : "",
		`font-size: ${r.size}px;`,
		`font-weight: ${r.weight};`,
		`line-height: ${r.lineHeight};`,
		`letter-spacing: ${r.spacing}em;`,
		`color: ${r.color};`,
		r.background !== "transparent" ? `background: ${r.background};` : "",
	].filter(Boolean);
	return `${sel} {\n\t${d.join("\n\t")}\n}`;
}

function apply(s: State) {
	if (family(s.font)) {
		root.style.setProperty("--font-sans", stack(s.font));
	} else root.style.removeProperty("--font-sans");
	root.style.setProperty("--fs-md", `${s.base}px`);
	root.style.setProperty("--weight-regular", String(s.regular));
	root.style.setProperty("--weight-medium", String(s.semibold));
	for (const [k, v] of Object.entries(s.colours)) root.style.setProperty(`--${k}`, v);
	let tag = document.getElementById("tweak-rules");
	if (!tag) {
		tag = document.createElement("style");
		tag.id = "tweak-rules";
		document.head.append(tag);
	}
	tag.textContent = Object.entries(s.rules)
		.map(([sel, r]) => ruleCss(`:root ${sel}`, r).replace(/;/g, " !important;"))
		.join("\n");
}

function css(s: State): string {
	const vars = [
		family(s.font) ? `--font-sans: ${stack(s.font)};` : "",
		`--fs-md: ${s.base}px;`,
		`--weight-regular: ${s.regular};`,
		`--weight-medium: ${s.semibold};`,
		...Object.entries(s.colours).map(([k, v]) => `--${k}: ${v};`),
	].filter(Boolean);
	return [`:root {\n\t${vars.join("\n\t")}\n}`, ...Object.entries(s.rules).map(([sel, r]) => ruleCss(sel, r))].join("\n\n");
}

const hex = (c: string) => {
	const m = c.match(/\d+(\.\d+)?/g);
	if (!m || c === "transparent" || (m.length === 4 && Number(m[3]) === 0)) return "transparent";
	return "#" + m.slice(0, 3).map((n) => Math.round(Number(n)).toString(16).padStart(2, "0")).join("");
};

// Ways to name what was clicked, from narrowest to widest.
function selectors(el: Element): string[] {
	const out: string[] = [];
	const cls = [...el.classList].filter((c) => !c.startsWith("tp-"));
	if (cls.length > 1) out.push("." + cls.join("."));
	for (const c of cls) out.push("." + c);
	const parent = el.parentElement?.closest("[class]");
	const pc = parent?.classList[0];
	if (pc) out.push(`.${pc} ${el.tagName.toLowerCase()}`);
	if (!out.length) out.push(el.tagName.toLowerCase());
	return [...new Set(out)];
}

function pick(): Promise<Element | null> {
	return new Promise((done) => {
		const box = document.createElement("div");
		box.style.cssText = "position:fixed;pointer-events:none;z-index:9999;outline:2px solid #3d63dd;background:rgb(61 99 221 / 0.08);border-radius:2px";
		document.body.append(box);
		const inPane = (t: EventTarget | null) => t instanceof Element && !!t.closest(".tp-dfwv");
		const move = (e: MouseEvent) => {
			if (inPane(e.target) || !(e.target instanceof Element)) return;
			const r = e.target.getBoundingClientRect();
			Object.assign(box.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px` });
		};
		const finish = (el: Element | null) => {
			removeEventListener("mousemove", move, true);
			removeEventListener("click", click, true);
			removeEventListener("keydown", key, true);
			box.remove();
			done(el);
		};
		const click = (e: MouseEvent) => {
			if (inPane(e.target)) return;
			e.preventDefault();
			e.stopPropagation();
			finish(e.target instanceof Element ? e.target : null);
		};
		const key = (e: KeyboardEvent) => e.key === "Escape" && finish(null);
		addEventListener("mousemove", move, true);
		addEventListener("click", click, true);
		addEventListener("keydown", key, true);
	});
}

async function open() {
	const { Pane } = await import("tweakpane");
	const saved = read();
	const style = getComputedStyle(root);
	const colours: Record<string, string> = {};
	for (const k of COLOURS) colours[k] = saved.colours?.[k] ?? style.getPropertyValue(`--${k}`).trim();
	const s: State = {
		font: saved.font ?? BUNDLED,
		base: saved.base ?? 15,
		regular: saved.regular ?? 400,
		semibold: saved.semibold ?? 600,
		colours: saved.colours ?? {},
		rules: saved.rules ?? {},
	};
	apply(s);

	const pane = new Pane({ title: "Design", expanded: true }) as unknown as Folder;
	pane.element.parentElement!.style.zIndex = "10000";
	pane.element.parentElement!.style.width = "300px";
	const change = () => {
		apply(s);
		save(s);
	};
	const fontOptions = Object.fromEntries(FONTS.map((f) => [f, f]));

	let element: Folder | null = null;
	const edit = (sel: string, el: Element | null) => {
		element?.dispose();
		if (!s.rules[sel]) {
			const c = el ? getComputedStyle(el) : null;
			s.rules[sel] = {
				font: BUNDLED,
				size: c ? parseFloat(c.fontSize) : 15,
				weight: c ? Number(c.fontWeight) : 400,
				lineHeight: c && c.lineHeight !== "normal" ? Math.round((parseFloat(c.lineHeight) / parseFloat(c.fontSize)) * 100) / 100 : 1.4,
				spacing: c && c.letterSpacing !== "normal" ? Math.round((parseFloat(c.letterSpacing) / parseFloat(c.fontSize)) * 1000) / 1000 : 0,
				color: c ? hex(c.color) : "#000000",
				background: c ? hex(c.backgroundColor) : "transparent",
			};
		}
		const r = s.rules[sel];
		const f = pane.addFolder({ title: `Picked: ${sel}` });
		element = f;
		if (el) {
			const opts = selectors(el);
			const which = { applies: sel };
			f.addBinding(which, "applies", { label: "applies to", options: Object.fromEntries(opts.map((o) => [o, o])) }).on("change", (e) => {
				const next = e.value as string;
				if (next === sel) return;
				s.rules[next] = { ...r };
				delete s.rules[sel];
				change();
				edit(next, el);
			});
		}
		f.addBinding(r, "font", { options: fontOptions }).on("change", change);
		f.addBinding(r, "size", { min: 9, max: 48, step: 0.5 }).on("change", change);
		f.addBinding(r, "weight", { min: 100, max: 900, step: 50 }).on("change", change);
		f.addBinding(r, "lineHeight", { label: "line height", min: 0.8, max: 2.2, step: 0.02 }).on("change", change);
		f.addBinding(r, "spacing", { label: "letter spacing", min: -0.08, max: 0.2, step: 0.005 }).on("change", change);
		f.addBinding(r, "color", { view: "color" }).on("change", change);
		f.addBinding(r, "background", { view: "color" }).on("change", change);
		f.addButton({ title: "Remove this rule" }).on("click", () => {
			delete s.rules[sel];
			change();
			f.dispose();
			element = null;
		});
	};

	pane.addButton({ title: "Pick element (Esc cancels)" }).on("click", async () => {
		const el = await pick();
		if (el) edit(selectors(el)[0], el);
	});

	const type = pane.addFolder({ title: "Whole page: type", expanded: false });
	type.addBinding(s, "font", { options: fontOptions }).on("change", change);
	type.addBinding(s, "base", { label: "size", min: 12, max: 18, step: 0.5 }).on("change", change);
	type.addBinding(s, "regular", { min: 200, max: 700, step: 50 }).on("change", change);
	type.addBinding(s, "semibold", { min: 300, max: 900, step: 50 }).on("change", change);

	const col = pane.addFolder({ title: "Whole page: colours", expanded: false });
	for (const k of COLOURS) {
		col.addBinding(colours, k, { view: "color" }).on("change", (e) => {
			s.colours[k] = e.value as string;
			change();
		});
	}

	const picked = Object.keys(s.rules);
	if (picked.length) {
		const list = pane.addFolder({ title: `Styled elements (${picked.length})`, expanded: false });
		for (const sel of picked) list.addButton({ title: sel }).on("click", () => edit(sel, document.querySelector(sel)));
	}

	pane.addButton({ title: "Copy CSS" }).on("click", () => {
		void navigator.clipboard?.writeText(css(s));
	});
	pane.addButton({ title: "Reset everything" }).on("click", () => {
		try {
			localStorage.removeItem(KEY);
		} catch {}
		location.reload();
	});
	pane.addButton({ title: "Close" }).on("click", () => pane.dispose());
}

export function startTweak() {
	const saved = read();
	if (Object.keys(saved).length) {
		apply({ font: BUNDLED, base: 15, regular: 400, semibold: 600, colours: {}, rules: {}, ...saved } as State);
	}
	if (new URLSearchParams(location.search).has("tweak")) void open();
	document.addEventListener("keydown", (e) => {
		if (e.altKey && e.shiftKey && e.code === "KeyT") void open();
	});
}
