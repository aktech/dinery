// What an agent serves, on its terminal screen: the sandbox's Chrome and
// every port. A desk gets a dock beside the terminal; a phone gets a rail
// of ports above it and a sheet with everything.

import { hoverFollow, useSlider } from "./motion";
import { Fragment } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { Row } from "./model";
import { forwardCommand, nextPortChange, onLan, portEntries, portFailure, portNews, previewNote, sandboxUrl, trackPorts, type TrackedPort } from "./ports";
import { useChrome } from "./browser/chrome";
import { desktop } from "./shell";
import { AuditPane } from "./audit-pane";
import { NetPane } from "./net-pane";
import { ChangesPane } from "./changes-pane";
import { DOCK_DEFAULT, DOCK_MIN, dragDockWidth, loadDockWidth, nudgeDockWidth, saveDockWidth, type KV } from "./dock-width";
import { Button, Icon, MOD, toast } from "./ui";
import { copyText, domFallback } from "./copy";

/** The ports to show, with new and closed ones marked, redrawn when a mark expires. `news` says what just opened. */
export function usePorts(row: Row): { ports: TrackedPort[]; news: string } {
	const seen = useRef<{ ws: string; ports: TrackedPort[] } | null>(null);
	const news = useRef("");
	const [, tick] = useState(0);
	const at = Date.now();
	const ports = trackPorts(seen.current?.ws === row.workspace.id ? seen.current.ports : null, portEntries(row.workspace), at);
	seen.current = { ws: row.workspace.id, ports };
	news.current = portNews(ports, at) ?? news.current;
	const wait = nextPortChange(ports, at);
	useEffect(() => {
		if (wait === null) return;
		const t = setTimeout(() => tick((n) => n + 1), wait + 20);
		return () => clearTimeout(t);
	});
	return { ports, news: news.current };
}

/** How the row's machine said its previews open; absent from machines too old to say. */
const pathOf = (dine: Dine, row: Row) => dine.states.get(row.machine.id)?.previews;

/** On the home network path pages load from the machine's address there, so the device must be on that network. */
const lanOnly = (dine: Dine, row: Row) => (onLan(dine.previewOrigin, pathOf(dine, row)) ? `Pages load only on ${row.machine.name}'s network or tailnet.` : null);

/** Opens a port's page: in a tab opened during the tap (so pop-up blockers allow it), or the system browser on the
 * desktop app. `fail` gets why it did not open, in words for the owner. */
export function openPortPage(dine: Dine, row: Row, port: number, fail: (why: string) => void) {
	const failed = (e: unknown) => {
		const message = e instanceof Error ? e.message : String(e);
		fail(portFailure(port, message, { lan: onLan(dine.previewOrigin, pathOf(dine, row)), machine: row.machine.name }));
	};
	if (desktop) return void dine.openPreview(row.machine, row.workspace.id, port, (url) => void desktop?.openExternal(url).catch(failed)).catch(failed);
	const win = window.open("about:blank", "_blank");
	if (!win) return failed(new Error("the browser blocked the new tab. Allow pop-ups for this app"));
	dine.openPreview(row.machine, row.workspace.id, port, (url) => (win.location.href = url)).catch((e) => {
		win.close();
		failed(e);
	});
}

/** Opens ports as pages (openPortPage). `errors` says why each port that failed did not open; `last` is the port that
 * failed most recently. */
function useOpener(dine: Dine, row: Row) {
	const [errors, setErrors] = useState<Record<number, string>>({});
	const [last, setLast] = useState<number | null>(null);
	const open = (port: number) => {
		setErrors(({ [port]: _, ...rest }) => rest);
		openPortPage(dine, row, port, (text) => {
			setErrors((all) => ({ ...all, [port]: text }));
			setLast(port);
		});
	};
	return { open, errors, last };
}

// A plain http page (the LAN app on a phone) has no navigator.clipboard: copyText falls back.
const copy = (text: string) => copyText(text, { clipboard: navigator.clipboard, fallback: domFallback }).then((ok) => (ok ? toast("Copied the command") : toast("This browser would not copy. Select the command and copy it.", "bad")));

/** Copies a fresh one-time link to a port, to open it in another browser. The link is asked
 * for inside the tap, so Safari, which copies only during one, waits for it. */
function copyPreviewLink(dine: Dine, row: Row, port: number) {
	const link = dine.previewLink(row.machine, row.workspace.id, port);
	const done = () => toast(`Copied a link to port ${port}. It opens the page once, within 2 minutes.`);
	const fail = (e: unknown) => toast(`Could not copy a link to port ${port}: ${e instanceof Error ? e.message : String(e)}`, "bad");
	const item = typeof ClipboardItem === "undefined" ? null : new ClipboardItem({ "text/plain": link.then((url) => new Blob([url], { type: "text/plain" })) });
	const plain = () =>
		link.then(async (url) => {
			if (!(await copyText(url, { clipboard: navigator.clipboard, fallback: domFallback }))) throw new Error("this browser would not copy it");
		});
	const copied = item ? navigator.clipboard.write([item]).catch(plain) : plain();
	copied.then(done, fail);
}

const tabWords = desktop ? "your browser" : "a new tab";

/** Whether a scroller has more to the right, so its edge can fade. */
function useMoreRight<T extends HTMLElement>() {
	const ref = useRef<T>(null);
	const [more, setMore] = useState(false);
	useEffect(() => {
		const el = ref.current;
		if (!el) return;
		const check = () => setMore(el.scrollLeft + el.clientWidth < el.scrollWidth - 1);
		check();
		const ro = new ResizeObserver(check);
		ro.observe(el);
		el.addEventListener("scroll", check, { passive: true });
		return () => {
			ro.disconnect();
			el.removeEventListener("scroll", check);
		};
	});
	return { ref, more };
}

/** A phone's row of ports above the terminal: one tap opens a page. The last button opens everything, the browser too.
 * A port that did not open says why under the rail, so nothing covers the terminal. */
/** A phone's ports: one chip with the newest open port and how many more, opening the full list (PortSheet). Nothing
 * while no port is open. */
export function PortChip({ ports, onAll }: { ports: TrackedPort[]; onAll: () => void }) {
	const live = ports.filter((p) => p.state !== "closed");
	if (live.length === 0) return null;
	const first = live[0];
	return (
		<button type="button" class="port-chip" aria-label={`${live.length === 1 ? "1 port" : `${live.length} ports`} open: ${live.map((p) => p.port).join(", ")}. All ports and the browser`} onClick={onAll}>
			<span class="port-plate">:{first.port}</span>
			{live.some((p) => p.state === "new") && <span class="port-new-dot" aria-hidden="true" />}
			{live.length > 1 && <span class="port-chip-more">+{live.length - 1}</span>}
		</button>
	);
}

export function PortRail({ dine, row, ports, exited, onAll }: { dine: Dine; row: Row; ports: TrackedPort[]; exited: boolean; onAll: () => void }) {
	const { open, errors, last } = useOpener(dine, row);
	const error = last !== null && ports.some((p) => p.port === last && p.state !== "closed") ? errors[last] : undefined;
	const { ref, more } = useMoreRight<HTMLElement>();
	const lan = ports.some((p) => p.openable) ? lanOnly(dine, row) : null;
	return (
		<div class="port-rail-box">
			<div class="port-rail-wrap">
				{ports.length === 0 ? (
					<p class="rail-empty">
						<span class="ports-empty-mark" aria-hidden="true" />
						{exited ? "No ports open." : "No ports yet. Servers show up here."}
					</p>
				) : (
					<nav ref={ref} class={`term-ports port-rail${more ? " more" : ""}`} aria-label="Ports">
						{ports.map((p) => (
							<button
								key={p.port}
								class={`rail-port is-${p.state}`}
								data-port={p.port}
								disabled={p.state === "closed"}
								aria-label={p.openable ? `Open port ${p.port}${p.title ? `, ${p.title},` : ""} in ${tabWords}` : `Copy the command that forwards port ${p.port}`}
								onClick={() => (p.openable ? open(p.port) : void copy(forwardCommand(row.workspace.id, p.port)))}
							>
								<span class="rail-port-top">
									<span class="port-plate">:{p.port}</span>
									{p.state === "new" && <span class="port-new-dot" aria-hidden="true" />}
									{p.openable ? <Icon.open size={14} /> : <Icon.copy size={13} />}
								</span>
								<span class="rail-port-title">{p.state === "closed" ? "Closed" : (p.title ?? (p.openable ? "No page title" : "Not a web page"))}</span>
							</button>
						))}
					</nav>
				)}
				<button class="rail-all" aria-label="All ports and the browser" onClick={onAll}>
					<Icon.list size={18} />
				</button>
			</div>
			{error && (
				<p class="rail-note rail-error" role="alert">
					<Icon.alert size={13} />
					<span>{error}</span>
				</p>
			)}
			{lan && !error && (
				<p class="rail-note">
					<Icon.server size={13} />
					{lan}
				</p>
			)}
		</div>
	);
}

/** Every port as a row of one plate: the row opens the page in a new tab; the globe opens it in the sandbox's browser. */
function PortList({ dine, row, ports, onBrowser, inSheet }: { dine: Dine; row: Row; ports: TrackedPort[]; onBrowser: (url?: string) => void; inSheet?: boolean }) {
	const { open, errors } = useOpener(dine, row);
	return (
		<ul class={inSheet ? "port-list" : "port-list term-ports"} aria-label="Ports">
			{ports.map((p) => {
				const closed = p.state === "closed";
				const cmd = forwardCommand(row.workspace.id, p.port);
				const flag = p.state === "new" ? <span class="port-flag new">New</span> : closed ? <span class="port-flag closed">Closed</span> : null;
				return (
					<li key={p.port} class={`port-row is-${p.state} kind-${p.kind}`}>
						{p.openable ? (
							<div class="port-row-line">
								<button class="port-row-main" data-port={inSheet ? undefined : p.port} disabled={closed} aria-label={`Open port ${p.port} in ${tabWords}`} onClick={() => open(p.port)}>
									<span class="port-plate">:{p.port}</span>
									<span class="port-row-text">
										<strong class={`port-title${p.title ? "" : " untitled"}`}>{p.title ?? (p.kind === "http" ? "No page title" : `localhost:${p.port}`)}</strong>
										{flag}
									</span>
									<Icon.open size={16} />
								</button>
								<button class="port-row-act" disabled={closed} aria-label={`Copy a one-time link to port ${p.port}`} title="Copy a link to open it in another browser" onClick={() => copyPreviewLink(dine, row, p.port)}>
									<Icon.link size={18} />
								</button>
								<button class="port-row-act" disabled={closed} aria-label={`Open port ${p.port} in the sandbox's browser`} title="Open in the sandbox's browser" onClick={() => onBrowser(sandboxUrl(p.port))}>
									<Icon.globe size={18} />
								</button>
							</div>
						) : (
							<div class="port-row-other">
								<div class="port-row-head">
									<span class="port-plate">:{p.port}</span>
									<span class="port-kind">
										<Icon.plug size={14} />
										Not a web page, reach it from {row.machine.name}:
									</span>
									{flag}
								</div>
								<div class="port-cmd">
									<code>
										{cmd.split(" ").map((word, i) => (
											<Fragment key={i}>
												{i > 0 && " "}
												<span class="cmd-word">{word}</span>
											</Fragment>
										))}
									</code>
									<button class="port-row-act" data-port={inSheet ? undefined : p.port} disabled={closed} aria-label={`Copy the command that forwards port ${p.port}`} onClick={() => void copy(cmd)}>
										<Icon.copy size={17} />
									</button>
								</div>
							</div>
						)}
						{errors[p.port] && !closed && (
							<p class="port-error" role="alert">
								<Icon.alert size={14} />
								<span>{errors[p.port]}</span>
							</p>
						)}
					</li>
				);
			})}
		</ul>
	);
}

/** The sandbox's Chrome: a live picture of its page, or how to start it. */
function BrowserCard({ dine, row, onBrowser }: { dine: Dine; row: Row; onBrowser: (url?: string) => void }) {
	const c = useChrome(dine, row, { maxWidth: 560, maxHeight: 350, quality: 55 });
	const [starting, setStarting] = useState(false);
	useEffect(() => {
		if (c.state !== "off") setStarting(false);
	}, [c.state]);
	if (c.state === "off")
		return (
			<div class="chrome-card off">
				<div class="chrome-shot empty" aria-hidden="true">
					<Icon.globe size={26} />
				</div>
				<div class="chrome-meta">
					<strong>{starting ? "Starting Chrome" : "Chrome is off"}</strong>
					<span>The agent drives it with Playwright. Start it to watch and click it here.</span>
				</div>
				<Button
					class="chrome-start"
					disabled={starting}
					onClick={() => {
						setStarting(true);
						void c.turnOn().catch(() => setStarting(false));
					}}
					busy={starting}
					icon={Icon.globe}
				>
					{starting ? "Starting" : "Start the browser"}
				</Button>
				{c.error && <p class="port-error">{c.error}</p>}
			</div>
		);
	return (
		<button class={`chrome-card is-${c.state}`} aria-label={`Open the sandbox's browser${c.title ? `, showing ${c.title}` : ""}`} onClick={() => onBrowser()}>
			<span class="chrome-shot">
				{c.frame ? <img src={c.frame} alt="" draggable={false} /> : <span class="chrome-wait">{c.state === "error" ? <Icon.unplugged size={22} /> : <span class="spinner" />}</span>}
				{c.state === "live" && <span class="chrome-live">Live</span>}
			</span>
			<span class="chrome-meta">
				<strong>{c.state === "error" ? "Cannot show the browser" : c.title || (c.state === "connecting" ? "Connecting to Chrome" : "Untitled page")}</strong>
				<span class={c.state === "error" ? "" : "chrome-url"}>{c.state === "error" ? (c.error ?? "The connection closed. Open it to reconnect.") : c.url.replace(/^https?:\/\//, "") || "Chrome in the sandbox"}</span>
			</span>
			<Icon.chevron size={18} />
		</button>
	);
}

/** How pages of this machine open: at their own address under its preview domain, or on its home network. */
function LanNote({ dine, row }: { dine: Dine; row: Row }) {
	const note = previewNote(dine.previewOrigin, row.machine.name, pathOf(dine, row));
	if (!note) return null;
	return (
		<p class="lan-note">
			<Icon.server size={16} />
			<span>{note}</span>
		</p>
	);
}

function Everything({ dine, row, ports, onBrowser, inSheet, only }: { dine: Dine; row: Row; ports: TrackedPort[]; onBrowser: (url?: string) => void; inSheet?: boolean; only?: "browser" | "ports" }) {
	const live = ports.filter((p) => p.state !== "closed").length;
	return (
		<>
			{only !== "ports" && (
				<section class="dock-section">
					<h2 class={inSheet || only ? "visually-hidden" : "dock-h"}>
						<Icon.globe size={14} />
						Browser
					</h2>
					<BrowserCard dine={dine} row={row} onBrowser={onBrowser} />
				</section>
			)}
			{only !== "browser" && (
			<section class="dock-section">
				<h2 class={only ? "visually-hidden" : "dock-h"}>
					<Icon.port size={14} />
					Ports
					{live > 0 && <span class="dock-count">{live}</span>}
				</h2>
				{ports.some((p) => p.openable) && <LanNote dine={dine} row={row} />}
				{ports.length > 0 ? (
					<PortList dine={dine} row={row} ports={ports} onBrowser={onBrowser} inSheet={inSheet} />
				) : (
					<div class="ports-empty">
						<span class="ports-empty-mark" aria-hidden="true" />
						<p>
							<strong>No ports yet</strong>
							When the agent starts a server, such as a dev server on 3000, it shows up here with its page title.
						</p>
					</div>
				)}
			</section>
			)}
		</>
	);
}

/** A desk's panel beside the terminal: close it from its tab bar, resize it by dragging its left edge. */
export function Dock(props: { dine: Dine; row: Row; ports: TrackedPort[]; onBrowser: (url?: string) => void; onClose: () => void }) {
	const [tab, setTab] = useState<"changes" | "browser" | "ports" | "audit" | "network">("changes");
	const [width, setWidth] = useState(() => loadDockWidth(store(), window.innerWidth));
	const live = props.ports.filter((p) => p.state !== "closed").length;
	const TABS: ["changes" | "browser" | "ports" | "audit" | "network", string][] = [
		["changes", "Changes"],
		["browser", "Browser"],
		["ports", "Ports"],
		["audit", "Audit"],
		["network", "Network"],
	];
	const slider = useSlider<HTMLDivElement>(`${tab}`);
	const drag = useRef<{ x: number; w: number } | null>(null);
	const set = (w: number) => {
		setWidth(w);
		saveDockWidth(store(), w);
	};
	return (
		<aside class="dock" style={{ "--dock-w": `${width}px` }} aria-label="Changes, browser and ports">
			<div
				class="dock-edge"
				role="separator"
				aria-orientation="vertical"
				aria-label="Resize the side panel"
				title="Drag to resize, double-click to reset"
				aria-valuenow={width}
				aria-valuemin={DOCK_MIN}
				tabIndex={0}
				onPointerDown={(e) => {
					e.currentTarget.setPointerCapture(e.pointerId);
					drag.current = { x: e.clientX, w: width };
				}}
				onPointerMove={(e) => {
					if (drag.current) setWidth(dragDockWidth(drag.current.w, drag.current.x, e.clientX, window.innerWidth));
				}}
				onPointerUp={(e) => {
					if (!drag.current) return;
					set(dragDockWidth(drag.current.w, drag.current.x, e.clientX, window.innerWidth));
					drag.current = null;
				}}
				onDblClick={() => set(DOCK_DEFAULT)}
				onKeyDown={(e) => {
					if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
					e.preventDefault();
					set(nudgeDockWidth(width, e.key, window.innerWidth));
				}}
			/>
			<div class="dock-tabs" role="tablist" ref={slider} {...hoverFollow}>
				<span class="tab-hover" aria-hidden="true" />
				{TABS.map(([id, label]) => (
					<button key={id} role="tab" aria-selected={tab === id} class={tab === id ? "on" : ""} onClick={() => setTab(id)}>
						{label}
						{id === "ports" && live > 0 && <span class="dock-count">{live}</span>}
					</button>
				))}
				<button class="icon-btn dock-close" aria-label="Close side panel" title={`Close side panel (${MOD}+.)`} onClick={props.onClose}>
					<Icon.close size={16} />
				</button>
			</div>
			<div class="dock-pane" role="tabpanel">
				{tab === "changes" && <ChangesPane dine={props.dine} row={props.row} />}
				{tab === "browser" && <Everything {...props} only="browser" />}
				{tab === "ports" && <Everything {...props} only="ports" />}
				{tab === "audit" && <AuditPane dine={props.dine} row={props.row} />}
				{tab === "network" && <NetPane dine={props.dine} row={props.row} />}
			</div>
		</aside>
	);
}

/** Local storage, or null where the browser blocks it. */
function store(): KV | null {
	try {
		return localStorage;
	} catch {
		return null;
	}
}

/** A phone's sheet with the browser and every port, from the rail. */
export function PortSheet({ onClose, closing, ...props }: { dine: Dine; row: Row; ports: TrackedPort[]; onBrowser: (url?: string) => void; onClose: () => void; closing: boolean }) {
	useEffect(() => {
		const on = (e: KeyboardEvent) => e.key === "Escape" && onClose();
		window.addEventListener("keydown", on);
		return () => window.removeEventListener("keydown", on);
	}, [onClose]);
	return (
		<div class={`menu-wrap${closing ? " closing" : ""}`}>
			<div class="menu-scrim" onClick={onClose} />
			<div class="port-sheet" role="dialog" aria-label="Ports and browser">
				<span class="sheet-grab" aria-hidden="true" />
				<div class="port-sheet-head">
					<strong>Ports and browser</strong>
					<button class="icon-btn" aria-label="Close" onClick={onClose}>
						<Icon.close size={18} />
					</button>
				</div>
				<div class="port-sheet-body">
					<Everything {...props} inSheet />
				</div>
			</div>
		</div>
	);
}
