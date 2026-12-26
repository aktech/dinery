// The app's own icons: every sidebar row, header tool and settings section. One set for every direction: the app's
// Lucide icons (ui.tsx), one stroke width, in the colour of the text they sit in.

import type { JSX } from "preact";
import { Menu, PanelLeft } from "lucide-preact";
import type { SectionId } from "./settings-sections";
import { GitHubMark } from "./logos/marks";
import { Icon } from "./ui";
import { LookDesk } from "./look-art";

type P = { size?: number };
type C = (p: P) => JSX.Element;

const lucide = (L: typeof Menu): C => ({ size = 20 }: P) => <L size={size} strokeWidth={1.75} aria-hidden="true" />;

export const Riso = {
	chat: Icon.comment,
	agents: Icon.bot,
	workflows: Icon.workflow,
	artifacts: Icon.file,
	transcripts: Icon.transcript,
	schedules: Icon.clock,
	hosts: Icon.server,
	network: Icon.network,
	github: ({ size = 20 }: P) => <GitHubMark size={size} />,
	settings: Icon.settings,
	search: Icon.search,
	bell: Icon.bell,
	plus: Icon.plus,
	folder: Icon.folder,
	moon: Icon.moon,
	sun: Icon.sun,
	contrast: Icon.contrast,
	key: Icon.key,
	cpu: Icon.cpu,
	plug: Icon.plug,
	globe: Icon.globe,
	box: Icon.box,
	users: Icon.users,
	voice: Icon.voice,
	palette: Icon.palette,
	panel: lucide(PanelLeft),
	menu: lucide(Menu),
} satisfies Record<string, C>;

/** Each Settings section's icon, for the settings sidebar and its breadcrumb. */
export const RISO_SECTION: Record<SectionId, C> = {
	"agent-defaults": Riso.agents,
	credentials: Riso.key,
	providers: Riso.cpu,
	connectors: Riso.plug,
	"browser-profiles": Riso.globe,
	sandboxes: Riso.box,
	machines: Riso.hosts,
	users: Riso.users,
	notifications: Riso.bell,
	voice: Riso.voice,
	appearance: Riso.palette,
};

/** The empty chat's picture: the direction's own (look-art.tsx). */
export const RisoDesk = LookDesk;
