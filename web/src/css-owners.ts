// Which stylesheet styles which class on its own (css-owners.test.ts): a rule whose selector is one class, with or
// without plain pseudo-classes, inside any @media, @container or @supports, but not inside @keyframes or @font-face.

export type ClassRule = { cls: string; props: string[] };

/** A selector list split at its own commas, not those inside :is() or [attr]. */
function selectors(list: string): string[] {
	const out: string[] = [];
	let depth = 0;
	let start = 0;
	for (let i = 0; i < list.length; i++) {
		const c = list[i];
		if (c === "(" || c === "[") depth++;
		else if (c === ")" || c === "]") depth--;
		else if (c === "," && depth === 0) {
			out.push(list.slice(start, i).trim());
			start = i + 1;
		}
	}
	out.push(list.slice(start).trim());
	return out;
}

/** The selector's class, when the selector is that class alone with plain pseudo-classes (:hover) or a pseudo-element.
 * A functional one (:has(), :not()) narrows the rule to a context, as a parent selector does. */
const LONE_CLASS = /^\.(-?[_a-zA-Z][\w-]*)(?::{1,2}[\w-]+)*$/;

/** Every rule in css that styles one class on its own, in source order, with the properties it sets. */
export function classRules(css: string): ClassRule[] {
	const src = css.replace(/\/\*[\s\S]*?\*\//g, "");
	const out: ClassRule[] = [];
	const heads: { head: string; body: number }[] = [];
	let start = 0;
	for (let i = 0; i < src.length; i++) {
		const c = src[i];
		if (c === '"' || c === "'") {
			const end = src.indexOf(c, i + 1);
			i = end < 0 ? src.length : end;
		} else if (c === "{") {
			heads.push({ head: src.slice(start, i).trim(), body: i + 1 });
			start = i + 1;
		} else if (c === "}") {
			const rule = heads.pop();
			if (rule && !rule.head.startsWith("@") && !heads.some((h) => /^@(-\w+-)?(keyframes|font-face)\b/.test(h.head))) {
				const props = [...src.slice(rule.body, i).matchAll(/(?:^|;)\s*([\w-]+)\s*:/g)].map((m) => m[1]);
				for (const sel of selectors(rule.head)) {
					const m = sel.match(LONE_CLASS);
					if (m) out.push({ cls: m[1], props });
				}
			}
			start = i + 1;
		} else if (c === ";") start = i + 1;
	}
	return out;
}

/** The properties the motion layer (motion.css) may set on another sheet's class: how it moves (a press's scale
 * included), never how it is laid out or coloured. */
const MOTION = /^(animation|transition)(-[\w-]+)?$|^(transform|transform-origin|will-change)$/;

/** Classes styled on their own by more than one sheet, sorted, each with its sheets sorted. A class in allow may be
 * styled by the sheets listed for it; motion.css may set motion properties on any class. */
export function sharedClasses(sheets: Record<string, string>, allow: Record<string, string[]> = {}): { cls: string; sheets: string[] }[] {
	const by = new Map<string, Set<string>>();
	for (const [sheet, css] of Object.entries(sheets)) {
		for (const r of classRules(css)) {
			if (sheet === "motion.css" && r.props.every((p) => MOTION.test(p))) continue;
			if (!by.has(r.cls)) by.set(r.cls, new Set());
			by.get(r.cls)!.add(sheet);
		}
	}
	return [...by]
		.filter(([cls, s]) => s.size > 1 && ![...s].every((sheet) => allow[cls]?.includes(sheet)))
		.map(([cls, s]) => ({ cls, sheets: [...s].sort() }))
		.sort((a, b) => a.cls.localeCompare(b.cls));
}
