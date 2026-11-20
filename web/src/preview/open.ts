// /__dine/open.html#<grant>: installs the preview worker with the grant the
// app made, removes the secret from the address bar, then loads the preview.

const statusLine = document.getElementById("status")!;

async function main() {
	const raw = location.hash.slice(1);
	history.replaceState(null, "", location.pathname);
	const grant = JSON.parse(atob(raw.replace(/-/g, "+").replace(/_/g, "/")));
	const reg = await navigator.serviceWorker.register("/__dine-sw.js", { scope: "/" });
	const worker = reg.active ?? reg.installing ?? reg.waiting;
	if (!worker) throw new Error("the preview worker did not install");
	if (worker.state !== "activated") await new Promise<void>((r) => worker.addEventListener("statechange", () => worker.state === "activated" && r()));
	const ack = new MessageChannel();
	const done = new Promise((r) => (ack.port1.onmessage = r));
	worker.postMessage(grant, [ack.port2]);
	await done;
	location.replace("/");
}

main().catch((e) => {
	statusLine.textContent = `This preview could not open: ${e instanceof Error ? e.message : e}`;
});

export {};
