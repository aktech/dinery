// The theme controls: a one-tap button at the right of every page's header
// and the three-way choice in the profile. Both change only this device.

import { useEffect, useState } from "preact/hooks";
import { nextTheme, themes, THEMES, type Theme } from "./theme";
import { Segmented } from "./segmented";
import { Riso } from "./riso";

const NAME: Record<Theme, string> = { system: "System", light: "Light", dark: "Dark" };
const ICON: Record<Theme, (p: { size?: number }) => preact.JSX.Element> = { system: Riso.contrast, light: Riso.sun, dark: Riso.moon };

/** This device's theme, re-rendering on every change to it or to the system's preference. */
export function useTheme() {
	const t = themes();
	const [, tick] = useState(0);
	useEffect(() => t.subscribe(() => tick((n) => n + 1)), [t]);
	return t;
}

/** Shows the current choice; each tap steps to the next. The page changing is the answer: no toast. */
export function ThemeButton() {
	const t = useTheme();
	const now = t.get();
	const next = nextTheme(now);
	const Now = ICON[now];
	return (
		<button
			class="icon-btn theme-btn"
			aria-label={`Theme: ${NAME[now]}. Click for ${NAME[next]}`}
			title={`Theme: ${NAME[now]}. Click for ${NAME[next]}`}
			onClick={() => t.set(next)}
		>
			<span key={now} class="m-icon">
				<Now />
			</span>
		</button>
	);
}

/** The three choices side by side; arrow keys move between them. */
export function ThemePicker() {
	const t = useTheme();
	return (
		<Segmented
			label="Theme"
			value={t.get()}
			onChange={(x) => t.set(x)}
			options={THEMES.map((x) => {
				const I = ICON[x];
				return {
					value: x,
					label: (
						<>
							<I size={18} />
							<span>{NAME[x]}</span>
						</>
					),
				};
			})}
		/>
	);
}
