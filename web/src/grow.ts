// A textarea that grows with its text: one line when short, taller as it
// wraps, up to its CSS max-height, after which it scrolls.

import type { RefObject } from "preact";
import { useLayoutEffect } from "preact/hooks";

/** Fits `ref`'s height to its text each time `value` changes. */
export function useGrow(ref: RefObject<HTMLTextAreaElement>, value: string) {
	useLayoutEffect(() => {
		const el = ref.current;
		if (!el) return;
		el.style.height = "auto";
		el.style.height = `${el.scrollHeight}px`;
	}, [value, ref.current]);
}
