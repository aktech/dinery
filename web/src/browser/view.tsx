// The sandbox's Chrome, on any screen: a live screencast you can tap,
// scroll and type into. The agent drives the same browser through
// Playwright MCP.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "../dine";
import { lineIndex, type Row } from "../model";
import { portEntries, sandboxUrl } from "../ports";
import { useChrome } from "./chrome";
import { Button, Icon } from "../ui";
import { HeaderSub } from "../page-header";
import { SignInBar } from "../browser-profiles";

/** `goTo` is a page to open as soon as the browser is live, starting it if it is off. */
export function BrowserView({ dine, row, goTo }: { dine: Dine; row: Row; goTo?: string }) {
	const c = useChrome(dine, row, { maxWidth: 1280, maxHeight: 800, quality: 70 });
	const img = useRef<HTMLImageElement>(null);
	const [text, setText] = useState("");
	const pending = useRef(goTo ?? null);
	// A sign-in being saved or cancelled closes its Chrome on purpose.
	const [leaving, setLeaving] = useState(false);
	const pages = portEntries(row.workspace).filter((p) => p.openable);

	useEffect(() => {
		if (!pending.current) return;
		if (c.state === "off") void c.turnOn();
		if (c.state === "live") {
			void c.link.current?.send("Page.navigate", { url: pending.current });
			pending.current = null;
		}
	}, [c.state]);

	const point = (e: MouseEvent | WheelEvent) => {
		const rect = img.current!.getBoundingClientRect();
		return {
			x: ((e.clientX - rect.left) * c.meta.current.deviceWidth) / rect.width,
			y: ((e.clientY - rect.top) * c.meta.current.deviceHeight) / rect.height,
		};
	};

	const click = (e: MouseEvent) => {
		const l = c.link.current;
		if (!l) return;
		const p = { ...point(e), button: "left", clickCount: 1 };
		void l.send("Input.dispatchMouseEvent", { type: "mousePressed", ...p }).then(() => l.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...p }));
	};

	const wheel = (e: WheelEvent) => {
		e.preventDefault();
		void c.link.current?.send("Input.dispatchMouseEvent", { type: "mouseWheel", ...point(e), deltaX: e.deltaX, deltaY: e.deltaY });
	};

	const key = (k: "Enter" | "Backspace" | "Tab") => {
		const code = { Enter: 13, Backspace: 8, Tab: 9 }[k];
		const l = c.link.current;
		const base = { key: k, code: k, windowsVirtualKeyCode: code, text: k === "Enter" ? "\r" : undefined };
		void l?.send("Input.dispatchKeyEvent", { type: "keyDown", ...base }).then(() => l.send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: code }));
	};

	const navigate = (target: string) => void c.link.current?.send("Page.navigate", { url: target });

	const go = (e: Event) => {
		e.preventDefault();
		navigate(/^[a-z]+:\/\//i.test(c.url) ? c.url : `http://${c.url}`);
	};

	const type = (e: Event) => {
		e.preventDefault();
		if (!text) return;
		void c.link.current?.send("Input.insertText", { text });
		setText("");
	};

	const here = (port: number) => {
		try {
			const u = new URL(c.url);
			return (u.hostname === "localhost" || u.hostname === "127.0.0.1") && Number(u.port || 80) === port;
		} catch {
			return false;
		}
	};

	return (
		<main class="term-screen browser-screen">
			<HeaderSub>
				<span class="page-bar-note">{c.title ? `${c.title}, in the sandbox's Chrome` : `Chrome in the sandbox on ${row.machine.name}`}</span>
			</HeaderSub>
			<span class={`term-line line-${lineIndex(dine, row.machine.id)}`} aria-hidden="true" />
			{c.state === "off" && (
				<section class="browser-off">
					<span class="browser-off-mark" aria-hidden="true">
						<Icon.globe size={28} />
					</span>
					<h2>The sandbox's browser is off</h2>
					<p>The agent drives it with Playwright, and you can watch and click it here.</p>
					<Button class="btn-primary btn-large" onClick={() => void c.turnOn()}>
						Start the browser
					</Button>
					{c.error && <p class="error-text">{c.error}</p>}
				</section>
			)}
			{c.state !== "off" && (
				<>
					<form class="urlbar" data-scratch onSubmit={go}>
						<button type="button" aria-label="Back" onClick={() => void c.link.current?.send("Runtime.evaluate", { expression: "history.back()" })}>
							<Icon.back size={18} />
						</button>
						<input aria-label="Address" value={c.url} onInput={(e) => c.setUrl(e.currentTarget.value)} autoCapitalize="off" autoCorrect="off" inputMode="url" spellcheck={false} />
						<button type="submit">Go</button>
					</form>
					{pages.length > 0 && (
						<nav class="page-jumps" aria-label="Pages this sandbox serves">
							{pages.map((p) => (
								<button key={p.port} type="button" aria-current={here(p.port) ? "page" : undefined} onClick={() => navigate(sandboxUrl(p.port))}>
									<span class="port-plate">:{p.port}</span>
									{p.title && <span class="page-jump-title">{p.title}</span>}
								</button>
							))}
						</nav>
					)}
					{c.state === "connecting" && (
						<p class="term-banner">
							<span class="spinner" aria-hidden="true" />
							<span>
								<strong>Connecting to the browser</strong>
								Chrome takes a few seconds to start.
							</span>
						</p>
					)}
					{c.state === "error" && !leaving && (
						<div class="term-banner bad" role="status">
							<span class="term-banner-icon">
								<Icon.unplugged size={18} />
							</span>
							<span>
								<strong>The browser connection closed</strong>
								{c.error ?? "The sandbox's Chrome stopped answering."}
							</span>
							<Button onClick={c.retry} icon={Icon.refresh}>
								Reconnect
							</Button>
						</div>
					)}
					<div class="viewport">{c.frame && <img ref={img} src={c.frame} alt="The sandbox's browser" data-testid="screen" onClick={click} onWheel={wheel} draggable={false} />}</div>
					<form class="typebar" data-scratch onSubmit={type}>
						<input aria-label="Type into the page" placeholder="Type into the page" value={text} onInput={(e) => setText(e.currentTarget.value)} autoCapitalize="off" />
						<button type="submit">Send</button>
						<button type="button" onClick={() => key("Enter")}>
							Enter
						</button>
						<button type="button" aria-label="Backspace" onClick={() => key("Backspace")}>
							<Icon.erase size={18} />
						</button>
					</form>
				</>
			)}
			{row.workspace.signin && <SignInBar dine={dine} machine={row.machine} workspace={row.workspace.id} name={row.workspace.signin} onLeaving={setLeaving} />}
		</main>
	);
}
