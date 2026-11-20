// On New agent, reached through the app's website: the one line that brings
// the work in a clone on the person's computer here (`<origin>/handoff`).
// The terminal shows a code to approve at /device.

import { useState } from "preact/hooks";
import { handoffLine } from "./resume";
import { Link } from "./link";
import { Command, Icon } from "./ui";

export function HandoffEntry({ origin }: { origin: string }) {
	const [open, setOpen] = useState(false);
	return (
		<>
			<button type="button" class="na-settings-toggle na-handoff-toggle" aria-expanded={open} aria-controls="na-handoff" onClick={() => setOpen(!open)}>
				<Icon.chevron size={16} />
				Bring work from my computer <span>· one line in your clone</span>
			</button>
			<div class="na-handoff" id="na-handoff" hidden={!open}>
				<Command text={handoffLine(origin)} />
				<p class="hint">Run it in your clone on macOS or Linux; there is nothing to install.</p>
				<p class="hint">
					It shows a code to approve{" "}
					<Link to={{ name: "device" }} class="link">
						here
					</Link>
					, then starts an agent that resumes your newest Claude Code conversation for that folder.
				</p>
			</div>
		</>
	);
}
