// The page a preview's plain address sends a browser to when it has no
// cookie for that preview (preview-auth.ts): once this app is signed in, it
// shows which preview and page the address asks for, and on a click asks
// the sandbox's machine for a one-time link to exactly that preview and goes
// back to it, or says why it cannot. Only a click mints: any website can send
// a browser here, and must not make it load a page of a sandbox unasked.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { inPlainWords } from "./machine-error";
import { backTo, findPreview, parsePreviewAsk, tooManyTries } from "./preview-auth";
import { Button, Icon, Logo } from "./ui";

/** How long the machines get to list their sandboxes. */
const WAIT_MS = 20_000;
const TRIES = "dine.preview-auth.";

function remember(host: string): boolean {
	try {
		const prev = JSON.parse(sessionStorage.getItem(TRIES + host) ?? "[]");
		const { tries, stop } = tooManyTries(Array.isArray(prev) ? prev.filter((t) => typeof t === "number") : [], Date.now());
		sessionStorage.setItem(TRIES + host, JSON.stringify(tries));
		return stop;
	} catch {
		return false;
	}
}

export function PreviewAuth({ dine, host, path }: { dine: Dine; host: string; path: string }) {
	const [ask] = useState(() => parsePreviewAsk(`?${new URLSearchParams({ host, path })}`));
	const [why, setWhy] = useState<string | null>(ask ? null : "This address names no preview.");
	const [, tick] = useState(0);
	const asked = useRef(false);
	const [busy, setBusy] = useState(false);
	useEffect(() => dine.subscribe(() => tick((n) => n + 1)), []);
	const found = ask && !why ? findPreview(ask, dine) : null;
	const waitingOn = useRef("");
	waitingOn.current = found?.kind === "wait" ? found.on : "";
	useEffect(() => {
		const t = setTimeout(() => !asked.current && waitingOn.current && setWhy((w) => w ?? `No answer in ${WAIT_MS / 1000} seconds from ${waitingOn.current}. The sandbox may be on a machine that is offline.`), WAIT_MS);
		return () => clearTimeout(t);
	}, []);
	useEffect(() => {
		if (found?.kind === "refuse") setWhy(found.why);
	});
	const open = () => {
		if (!ask || found?.kind !== "found" || asked.current) return;
		asked.current = true;
		setBusy(true);
		if (remember(ask.host)) return setWhy("This browser did not keep the preview's sign-in cookie, so it came back here again. Allow cookies for the preview's address, then open it again.");
		const { machine, workspace, port } = found;
		dine.request(machine, { op: "lan_preview", workspace, port }).then(
			(r) => {
				if (r.result === "error") return setWhy(inPlainWords(r.message, machine.name));
				const to = r.result === "lan_preview" ? backTo(r.url, ask) : null;
				if (!to) return setWhy(`${machine.name} sent a link to somewhere else than ${ask.host}.`);
				location.replace(to);
			},
			(e) => setWhy(inPlainWords(e instanceof Error ? e.message : String(e), machine.name)),
		);
	};
	const page = ask ? `${ask.host}${ask.path === "/" ? "" : ask.path}` : "";
	return (
		<main class="center" role={why ? "alert" : "status"}>
			<Logo height={28} />
			{why ? (
				<>
					<h1>You can't open this preview</h1>
					<p class="hint">{why}</p>
					<p class="hint">{ask?.host}</p>
				</>
			) : found?.kind === "found" ? (
				<>
					<h1>Open this preview?</h1>
					<p class="hint">{page}</p>
					<Button type="button" class="btn-primary" icon={Icon.open} busy={busy} onClick={open} autoFocus>
						Open preview
					</Button>
				</>
			) : (
				<>
					<h1>Finding the preview</h1>
					<p class="hint">{ask?.host}</p>
				</>
			)}
		</main>
	);
}
