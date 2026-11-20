// Moving to another screen from anywhere in the app, without passing a
// callback down: a screen sends the view it wants and the app shows it.

import type { ComponentChildren } from "preact";
import { formatRoute, parseRoute, type Route } from "./route";
import type { View } from "./view";

const GO = "dine:go";

/** Shows `view`; `replace` puts it in place of the current history entry (a saved form, so Back does not reopen it). */
export function goTo(view: View, how?: { replace?: boolean }) {
	dispatchEvent(new CustomEvent<{ view: View; replace: boolean }>(GO, { detail: { view, replace: !!how?.replace } }));
}

/** Shows the screen an app address names, such as a notification's `/a/<machine>/<agent>`. */
export function goToPath(path: string) {
	const [p, q = ""] = path.split("?");
	const route = parseRoute(p, q ? `?${q}` : "");
	dispatchEvent(new CustomEvent<{ view: View; replace: boolean; route: Route }>(GO, { detail: { view: route.view, replace: false, route } }));
}

/** Calls `on` with every view (or, from `goToPath`, whole route) a screen asks for; returns the unsubscribe. */
export function onGoTo(on: (view: View, replace: boolean, route?: Route) => void): () => void {
	const f = (e: Event) => {
		const d = (e as CustomEvent<{ view: View; replace: boolean; route?: Route }>).detail;
		on(d.view, d.replace, d.route);
	};
	addEventListener(GO, f);
	return () => removeEventListener(GO, f);
}

/** A link to a screen: a real address, so it can open in a new tab, and an in-app move on a plain click. */
export function Link({ to, class: cls, children, label, current }: { to: View; class?: string; children: ComponentChildren; label?: string; current?: boolean }) {
	return (
		<a
			class={cls}
			href={formatRoute({ view: to, nav: { kind: "all" }, filter: "all" })}
			aria-label={label}
			aria-current={current ? "page" : undefined}
			onClick={(e) => {
				if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button !== 0) return;
				e.preventDefault();
				goTo(to);
			}}
		>
			{children}
		</a>
	);
}
