// Signing this device in over the relay without a terminal (docs/pairing.md):
// it asks the machine on the pair ALPN and shows a code, which someone
// signed in types in Add a device and approves; or it opened Add a device's
// QR code (`/pair#t=...&m=...`), which asks with that one-time code, and
// whoever showed it approves this device and code. The screen moves on by
// itself. `dine device add` on the machine still works, folded away.

import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import { answerWithin, nextStep, readPairLink, showCode, type PairTarget } from "./pairing";
import type { MachineInfo, Request } from "./types";
import { Button, Command, Logo } from "./ui";
import { LookArt } from "./look-art";

type Shown = { kind: "asking" } | { kind: "code"; code: string; scanned: boolean } | { kind: "refused" } | { kind: "unreachable"; why: string };

/** How long a request may go unanswered before the screen says the machine cannot be reached. */
const ASK_MS = 10_000;

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

function sleep(ms: number, stop: AbortSignal): Promise<void> {
	return new Promise((resolve) => {
		const t = setTimeout(resolve, ms);
		stop.addEventListener("abort", () => (clearTimeout(t), resolve()), { once: true });
	});
}

export function SignIn({ dine }: { dine: Dine }) {
	const s = dine.signIn;
	const machine = s?.machine ?? null;
	// A link from Add a device, read once, and taken out of the address bar.
	const [scanned, setScanned] = useState<PairTarget | null>(() => readPairLink(location.pathname, location.hash));
	const [shown, setShown] = useState<Shown>({ kind: "asking" });
	const [linkError, setLinkError] = useState<string | null>(null);
	const [round, setRound] = useState(0);

	useEffect(() => {
		if (scanned) history.replaceState(null, "", "/");
	}, []);

	// The owner may still add this key at the machine: the screen moves on then too.
	useEffect(() => {
		if (!machine) return;
		const stop = new AbortController();
		void dine.waitUntilAdded(stop.signal).catch(() => {});
		return () => stop.abort();
	}, [machine?.id]);

	// Ask with a code, and keep asking while it waits (RFC 8628).
	useEffect(() => {
		if (!machine || !s) return;
		const stop = new AbortController();
		const run = async () => {
			let target = scanned;
			while (!stop.signal.aborted) {
				setShown({ kind: "asking" });
				let to: MachineInfo = machine;
				let req: Request = { op: "pair_start", name: s.deviceName };
				if (target) {
					try {
						to = dine.pairMachine(target);
						req = { op: "pair_redeem", token: target.token, name: s.deviceName };
					} catch (e) {
						setLinkError(message(e));
						target = null;
						setScanned(null);
					}
				}
				const r = await answerWithin(dine.pair(to, req), ASK_MS).catch((e) => ({ result: "error" as const, message: message(e) }));
				if (stop.signal.aborted) return;
				if (target && r.result === "error") {
					// A used or expired code: ask the usual way instead.
					setLinkError(`The scanned code did not work (${r.message}). Type the code below instead.`);
					target = null;
					setScanned(null);
					continue;
				}
				if (r.result !== "pair_started") {
					setShown({ kind: "unreachable", why: r.result === "error" ? r.message : `unexpected reply ${r.result}` });
					await sleep(15_000, stop.signal);
					continue;
				}
				setShown({ kind: "code", code: r.user_code, scanned: !!target });
				let interval = r.interval_secs;
				for (;;) {
					await sleep(interval * 1000, stop.signal);
					if (stop.signal.aborted) return;
					const p = await answerWithin(dine.pair(to, { op: "pair_poll", device_code: r.device_code }), ASK_MS).catch(() => null);
					if (!p || p.result !== "pair_status") continue;
					const step = nextStep(p.status, interval);
					if (step.kind === "wait") interval = step.interval;
					else if (step.kind === "admitted") return; // waitUntilAdded moves the screen on.
					else if (step.kind === "refused") return setShown({ kind: "refused" });
					else break;
				}
				target = null;
			}
		};
		void run();
		return () => stop.abort();
	}, [machine?.id, round]);

	return (
		<main class="screen plate-screen signin-screen">
			<div class="plate-stage">
				<Logo height={34} />
				<div class="plate signin nothing-yet">
					<span class="plate-rule" aria-hidden="true" />
					<div class="signin-body">
						<h1>Sign in to dine</h1>
						<p class="lead">Steer the coding agents on your machines from this screen.</p>
						{!s?.machine && <p class="error-text">This web app does not know which machine to sign in to. On the machine, run dine web-config and place its output next to the app as config.json.</p>}
						{s?.machine && (
							<div class="signin-device" data-device-key={s.deviceKey} data-device-name={s.deviceName}>
								{linkError && (
									<p class="error-text" role="alert">
										{linkError}
									</p>
								)}
								{shown.kind === "asking" && (
									<p class="hint signin-waiting" aria-live="polite">
										<span class="spinner" aria-hidden="true" />
										Asking {s.machine.name}
									</p>
								)}
								{shown.kind === "code" && (
									<>
										<p class="hint">
											{shown.scanned
												? "The device that showed the QR code now shows this device and a code. Check it is this code there, and approve:"
												: "On a phone or computer where you are signed in to dine, open Profile, Devices, Add a device, and type this code:"}
										</p>
										<p class="signin-code mono" aria-label={`Code ${shown.code.split("").join(" ")}`} data-user-code={shown.code}>
											{showCode(shown.code)}
										</p>
										<p class="hint signin-waiting" aria-live="polite">
											<span class="spinner" aria-hidden="true" />
											Waiting for approval
										</p>
										{!shown.scanned && <p class="hint">Or scan the QR code Add a device shows with this device's camera.</p>}
										{!shown.scanned && (
											<>
												<p class="hint">Nothing signed in yet? On the machine, run:</p>
												<Command text={`dine device approve ${showCode(shown.code)}`} />
											</>
										)}
									</>
								)}
								{shown.kind === "refused" && (
									<>
										<p class="error-text" role="alert">
											This device was refused.
										</p>
										<Button onClick={() => setRound((r) => r + 1)}>Ask again</Button>
									</>
								)}
								{shown.kind === "unreachable" && (
									<>
										<p class="error-text" role="alert">
											Could not reach {s.machine.name} ({shown.why}). Check this device is online. It tries again by itself every 15 s; meanwhile, add this device from a terminal below.
										</p>
										<Button onClick={() => setRound((r) => r + 1)}>Try again</Button>
									</>
								)}
								<details class="signin-terminal" open={shown.kind === "unreachable"}>
									<summary>Use a terminal instead</summary>
									<p class="hint">Run this on the machine; this screen moves on by itself once it has.</p>
									<Command text={`dine device add ${s.deviceKey} --name "${s.deviceName}"`} />
								</details>
							</div>
						)}
					</div>
				</div>
			</div>
			<LookArt where="signin" machine={s?.machine?.name} />
		</main>
	);
}
