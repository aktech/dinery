// A destructive button that asks once: the first press swaps its label for
// the question, the second press acts. It disarms by itself after a few
// seconds or when focus leaves it.

import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import { Button, Icon, type IconKind } from "./ui";

/** Whether a two-step control is armed; it disarms by itself after `ms`. */
export function useArmed(ms = 4000): [boolean, (on: boolean) => void] {
	const [armed, setArmed] = useState(false);
	useEffect(() => {
		if (!armed) return;
		const t = setTimeout(() => setArmed(false), ms);
		return () => clearTimeout(t);
	}, [armed, ms]);
	return [armed, setArmed];
}

/** `icon` and the children are the resting face; armed, it shows a warning and `confirm`. Icon-only when there are no children. */
export function ConfirmButton(props: { class?: string; disabled?: boolean; title?: string; icon: IconKind; label: string; confirm: string; children?: ComponentChildren; onConfirm: () => void }) {
	const [armed, setArmed] = useArmed();
	return (
		<Button
			type="button"
			class={`btn-danger ${props.class ?? ""}${armed ? " armed" : ""}`}
			disabled={props.disabled}
			icon={armed ? Icon.alert : props.icon}
			title={props.title}
			aria-label={armed ? `${props.label}: press again to confirm` : props.label}
			onBlur={() => setArmed(false)}
			onClick={() => {
				if (!armed) return setArmed(true);
				setArmed(false);
				props.onConfirm();
			}}
		>
			{armed ? props.confirm : props.children}
		</Button>
	);
}
