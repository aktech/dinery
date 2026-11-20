// A service's mark on its tile, the one way every provider and credential
// kind is drawn. The tile's size comes from where it sits (CSS); `size` is
// the mark's. A mark in fixed brand colours sits on a white chip so it reads
// on the dark theme too; a one-colour mark takes the text colour.

import type { JSX } from "preact";
import { KeyRound, KeySquare, Mic, Plug, type LucideIcon } from "lucide-preact";
import type { LogoKind } from "./kinds";
import { AgentMark, AnthropicMark, AwsMark, AzureMark, CloudflareMark, GitHubMark, GoogleCloudMark, GoogleMark, GrafanaMark, KubernetesMark, PostgresMark, VapiMark } from "./marks";

type Draw = (size: number) => JSX.Element;

const mark = (M: (p: { size?: number }) => JSX.Element): Draw => (size) => <M size={size} />;
const icon = (C: LucideIcon): Draw => (size) => <C size={size} strokeWidth={1.75} aria-hidden="true" />;

/**
 * Each kind's drawing, and how it sits: `chip`, on white (fixed colours);
 * `ink`, in the text colour (a one-colour logo); neither, a quiet icon.
 * `scale` evens out optical size: a wide, short mark (Cloudflare's cloud,
 * the AWS logo) draws a little larger.
 */
const KINDS: Record<LogoKind, { draw: Draw; tone?: "chip" | "ink"; scale?: number }> = {
	github: { draw: mark(GitHubMark), tone: "ink" },
	claude: { draw: (size) => <AgentMark brand="claude" size={size} />, tone: "chip" },
	anthropic: { draw: mark(AnthropicMark), tone: "ink" },
	openai: { draw: (size) => <AgentMark brand="openai" size={size} />, tone: "ink" },
	gemini: { draw: (size) => <AgentMark brand="gemini" size={size} />, tone: "chip" },
	google: { draw: mark(GoogleMark), tone: "chip" },
	cloudflare: { draw: mark(CloudflareMark), tone: "chip", scale: 1.2 },
	grafana: { draw: mark(GrafanaMark), tone: "chip" },
	aws: { draw: mark(AwsMark), tone: "ink", scale: 1.2 },
	gcp: { draw: mark(GoogleCloudMark), tone: "chip" },
	azure: { draw: mark(AzureMark), tone: "chip" },
	kubernetes: { draw: mark(KubernetesMark), tone: "chip" },
	postgres: { draw: mark(PostgresMark), tone: "chip" },
	ssh: { draw: icon(KeySquare) },
	// The same mark New agent's Agent grid wears for agy.
	antigravity: { draw: (size) => <AgentMark brand="antigravity" size={size} />, tone: "ink" },
	vapi: { draw: mark(VapiMark), tone: "ink" },
	key: { draw: icon(KeyRound) },
	plug: { draw: icon(Plug) },
	mic: { draw: icon(Mic) },
};

/** A provider's or credential kind's mark on its tile; a kind the app has no mark for draws a key. */
export function ServiceLogo({ kind, size = 18 }: { kind: LogoKind; size?: number }) {
	const k = KINDS[kind] ?? KINDS.key;
	return (
		<span class={`cred-icon cred-${kind}${k.tone ? ` logo-${k.tone}` : ""}`} aria-hidden="true">
			{k.draw(Math.round(size * (k.scale ?? 1)))}
		</span>
	);
}
