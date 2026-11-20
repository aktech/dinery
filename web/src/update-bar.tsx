// The offer to load a newer build (app-version.ts): the page never reloads on its own, unless its machines
// speak an API it cannot, and then this says so before it does.
import { useEffect, useState } from "preact/hooks";
import { FORCE_MS, update } from "./app-version";
import { Button, Icon } from "./ui";
import "./update-bar.css";

export function UpdateBar() {
	const [, redraw] = useState(0);
	useEffect(() => update.listen(() => redraw((n) => n + 1)), []);
	if (!update.ready()) return null;
	if (update.forced())
		return (
			<div class="update-bar" role="alert">
				<span>dine was updated and this page no longer works with it. Reloading in {FORCE_MS / 1000} seconds.</span>
				<Button class="btn-quiet" icon={Icon.refresh} onClick={() => update.take()}>
					Reload now
				</Button>
			</div>
		);
	return (
		<div class="update-bar" role="status">
			<span>New version of dine</span>
			<Button class="btn-quiet" icon={Icon.refresh} onClick={() => update.take()}>
				Reload
			</Button>
			<button class="icon-btn" aria-label="Dismiss" onClick={() => update.dismiss()}>
				{Icon.close({ size: 16 })}
			</button>
		</div>
	);
}
