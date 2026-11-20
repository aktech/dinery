// Every overlay (the sidebar drawer, menus, sheets, panels) closes when the app moves to another page, from wherever
// the move comes: an item tapped, Back, a link, a notification. The app announces each change of page once
// (main.tsx); an overlay listens with useOnRouteChange.

import { useEffect, useRef } from "preact/hooks";

const ROUTE = "dine:route";

/** Says the app is now on another page. */
export const announceRoute = () => dispatchEvent(new Event(ROUTE));

/** Runs `close` each time the app moves to another page. */
export function useOnRouteChange(close: () => void) {
	const f = useRef(close);
	f.current = close;
	useEffect(() => {
		const on = () => f.current();
		addEventListener(ROUTE, on);
		return () => removeEventListener(ROUTE, on);
	}, []);
}

/** Whether a finger's travel closes a drawer on the left: 50 px or more to the left, more sideways than up or down. */
export const swipeCloses = (dx: number, dy: number) => dx <= -50 && Math.abs(dx) > Math.abs(dy);
