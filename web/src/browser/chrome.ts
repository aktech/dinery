// A live link to the sandbox's Chrome: its screencast, address and title.
// The browser screen and the agent screen's thumbnail both watch it.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "../dine";
import type { Row } from "../model";

/** What the app needs from the DevTools protocol; `Cdp` over a tunnel, or the demo's stand-in. */
export interface ChromeLink {
	on(method: string, h: (params: any) => void): void;
	send(method: string, params?: object): Promise<any>;
	close(): void;
	onClose: (() => void) | null;
}

export type ChromeState = "off" | "connecting" | "live" | "error";

interface Meta {
	deviceWidth: number;
	deviceHeight: number;
}

/** Screencast size: the browser screen asks for full size, a thumbnail for less. */
export interface Cast {
	maxWidth: number;
	maxHeight: number;
	quality: number;
}

export function useChrome(dine: Dine, row: Row, cast: Cast) {
	const port = row.workspace.browser_port;
	const link = useRef<ChromeLink | null>(null);
	const meta = useRef<Meta>({ deviceWidth: 1280, deviceHeight: 800 });
	const [frame, setFrame] = useState<string | null>(null);
	const [state, setState] = useState<ChromeState>(port ? "connecting" : "off");
	const [error, setError] = useState<string | null>(null);
	const [title, setTitle] = useState("");
	const [url, setUrl] = useState("");
	const [attempt, setAttempt] = useState(0);

	// A sandbox still booting (a new sign-in's) has no Chrome to reach yet.
	const running = row.workspace.state === "running";
	useEffect(() => {
		if (!port) {
			setFrame(null);
			return setState("off");
		}
		if (!running) return setState("connecting");
		let alive = true;
		let timer: ReturnType<typeof setInterval> | undefined;
		setState("connecting");
		setError(null);
		(async () => {
			// Chrome takes a few seconds to start after it is switched on.
			let last: unknown;
			for (let i = 0; i < 20 && alive; i++) {
				try {
					const c = await dine.chrome(row.machine, row.workspace.id, port);
					if (!alive) return c.close();
					link.current = c;
					c.on("Page.screencastFrame", (p) => {
						meta.current = p.metadata;
						setFrame(`data:image/jpeg;base64,${p.data}`);
						void c.send("Page.screencastFrameAck", { sessionId: p.sessionId }).catch(() => {});
					});
					c.on("Page.frameNavigated", (p) => {
						if (!p.frame.parentId) setUrl(p.frame.url);
					});
					c.onClose = () => alive && setState("error");
					await c.send("Page.enable");
					await c.send("Page.startScreencast", { format: "jpeg", ...cast });
					const history = await c.send("Page.getNavigationHistory");
					setUrl(history.entries[history.currentIndex]?.url ?? "");
					const readTitle = () =>
						c.send("Runtime.evaluate", { expression: "document.title", returnByValue: true })
							.then((r) => alive && setTitle(String(r.result.value ?? "")))
							.catch(() => {});
					void readTitle();
					timer = setInterval(readTitle, 1000);
					setState("live");
					return;
				} catch (e) {
					last = e;
					await new Promise((r) => setTimeout(r, 1000));
				}
			}
			if (alive) {
				setError(last instanceof Error ? last.message : String(last));
				setState("error");
			}
		})();
		return () => {
			alive = false;
			clearInterval(timer);
			link.current?.close();
			link.current = null;
		};
	}, [port, running, row.machine.id, row.workspace.id, attempt]);

	/** Switches the sandbox's Chrome on; the link follows once the machine reports its port. */
	const turnOn = async () => {
		setError(null);
		const r = await dine.request(row.machine, { op: "browser", workspace: row.workspace.id, on: true });
		if (r.result === "error") setError(r.message);
	};

	return { state, error, frame, meta, url, setUrl, title, link, turnOn, retry: () => setAttempt((n) => n + 1) };
}
