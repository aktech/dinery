// A workflow's icon: one of a curated set of Lucide icons, by name. dined
// keeps the name (dine_proto::agents::icon_name turns an old emoji into one);
// a name this app does not know draws the workflow icon.

import { useState } from "preact/hooks";
import {
	Archive, Bell, BookOpen, Bot, Brain, Briefcase, Bug, Calendar, ChartLine, ClipboardList, Clock, Cloud, Code, Database, FileText, FlaskConical, Folder, GitBranch, GitMerge, GitPullRequest, Globe, GraduationCap, Headphones, HeartPulse, Image, Inbox, Key, Landmark, Layers, ListChecks, Lock, Mail, Megaphone, MessageSquare, Newspaper, NotebookPen, Package, Receipt, RefreshCw, Repeat, Rocket, Rss, Scale, Search, Send, Server, Shield, Sparkles, Terminal, Truck, Users, Wallet, Workflow, Wrench, Zap,
	type LucideIcon,
} from "lucide-preact";
import "./workflow-icons.css";

/** The icons a workflow may take, each with the words people search it by. */
export const WORKFLOW_ICONS: { name: string; Icon: LucideIcon; words: string }[] = [
	{ name: "workflow", Icon: Workflow, words: "steps automation flow" },
	{ name: "inbox", Icon: Inbox, words: "mail email triage gmail unread" },
	{ name: "mail", Icon: Mail, words: "email gmail message letter" },
	{ name: "send", Icon: Send, words: "email reply post outgoing" },
	{ name: "message-square", Icon: MessageSquare, words: "chat slack comment reply" },
	{ name: "megaphone", Icon: Megaphone, words: "announce marketing broadcast" },
	{ name: "calendar", Icon: Calendar, words: "meeting schedule date event" },
	{ name: "clock", Icon: Clock, words: "time timer daily schedule" },
	{ name: "bell", Icon: Bell, words: "alert notification reminder" },
	{ name: "repeat", Icon: Repeat, words: "recurring loop daily routine" },
	{ name: "refresh-cw", Icon: RefreshCw, words: "sync update refresh" },
	{ name: "file-text", Icon: FileText, words: "document report doc write" },
	{ name: "notebook-pen", Icon: NotebookPen, words: "notes journal write" },
	{ name: "book-open", Icon: BookOpen, words: "read docs documentation" },
	{ name: "newspaper", Icon: Newspaper, words: "news digest summary" },
	{ name: "rss", Icon: Rss, words: "feed news subscribe" },
	{ name: "folder", Icon: Folder, words: "files directory drive" },
	{ name: "archive", Icon: Archive, words: "backup store old" },
	{ name: "search", Icon: Search, words: "find research look up" },
	{ name: "globe", Icon: Globe, words: "web internet browse site" },
	{ name: "git-pull-request", Icon: GitPullRequest, words: "pull request pr review github" },
	{ name: "git-branch", Icon: GitBranch, words: "branch repository git" },
	{ name: "git-merge", Icon: GitMerge, words: "merge release git" },
	{ name: "bug", Icon: Bug, words: "issue triage error fix" },
	{ name: "code", Icon: Code, words: "programming develop software" },
	{ name: "terminal", Icon: Terminal, words: "shell command cli script" },
	{ name: "database", Icon: Database, words: "data sql storage" },
	{ name: "server", Icon: Server, words: "host machine infrastructure" },
	{ name: "cloud", Icon: Cloud, words: "deploy hosting aws gcp" },
	{ name: "rocket", Icon: Rocket, words: "deploy launch release ship" },
	{ name: "shield", Icon: Shield, words: "security audit protect" },
	{ name: "lock", Icon: Lock, words: "security private secret" },
	{ name: "key", Icon: Key, words: "credential password token" },
	{ name: "chart-line", Icon: ChartLine, words: "metrics analytics report graph" },
	{ name: "list-checks", Icon: ListChecks, words: "todo tasks checklist done" },
	{ name: "clipboard-list", Icon: ClipboardList, words: "plan tasks review" },
	{ name: "users", Icon: Users, words: "team people customers" },
	{ name: "briefcase", Icon: Briefcase, words: "work business job" },
	{ name: "wallet", Icon: Wallet, words: "money finance budget pay" },
	{ name: "receipt", Icon: Receipt, words: "invoice billing expense" },
	{ name: "landmark", Icon: Landmark, words: "bank finance tax" },
	{ name: "scale", Icon: Scale, words: "legal law contract" },
	{ name: "package", Icon: Package, words: "shipping order delivery release" },
	{ name: "truck", Icon: Truck, words: "shipping delivery logistics" },
	{ name: "wrench", Icon: Wrench, words: "tools maintenance fix settings" },
	{ name: "zap", Icon: Zap, words: "fast trigger automation" },
	{ name: "sparkles", Icon: Sparkles, words: "ai magic generate" },
	{ name: "bot", Icon: Bot, words: "agent assistant ai" },
	{ name: "brain", Icon: Brain, words: "think research ai memory" },
	{ name: "flask-conical", Icon: FlaskConical, words: "test experiment science lab" },
	{ name: "graduation-cap", Icon: GraduationCap, words: "learn study course" },
	{ name: "heart-pulse", Icon: HeartPulse, words: "health monitor status uptime" },
	{ name: "headphones", Icon: Headphones, words: "support help desk" },
	{ name: "image", Icon: Image, words: "photo picture media" },
	{ name: "layers", Icon: Layers, words: "stack group" },
];

const BY_NAME = new Map(WORKFLOW_ICONS.map((i) => [i.name, i.Icon]));

/** The icon named `name`; the workflow icon when the name is empty or not one of the set. */
export function WorkflowIcon({ name, size = 16 }: { name: string; size?: number }) {
	const I = BY_NAME.get(name) ?? Workflow;
	return <I size={size} aria-hidden="true" />;
}

/** The icons whose name or words hold every word typed. */
export function findIcons(q: string) {
	const words = q.toLowerCase().split(/[\s-]+/).filter(Boolean);
	return WORKFLOW_ICONS.filter((i) => {
		const text = `${i.name.replace(/-/g, " ")} ${i.words}`;
		return words.every((w) => text.includes(w));
	});
}

/** A search field over the curated icons; the chosen one is pressed. */
export function IconPicker({ value, onChange }: { value: string; onChange: (name: string) => void }) {
	const [q, setQ] = useState("");
	const shown = findIcons(q);
	return (
		<div class="icon-picker">
			<input class="input" type="search" aria-label="Search icons" placeholder="Search icons: mail, calendar, bug…" value={q} onInput={(e) => setQ(e.currentTarget.value)} autoCapitalize="off" spellcheck={false} />
			{shown.length ? (
				<div class="icon-grid" role="group" aria-label="Icons">
					{shown.map(({ name, Icon }) => (
						<button key={name} type="button" class="icon-choice" aria-label={name} aria-pressed={value === name} title={name} onClick={() => onChange(name)}>
							<Icon size={18} aria-hidden="true" />
						</button>
					))}
				</div>
			) : (
				<p class="hint">No icon matches “{q}”.</p>
			)}
		</div>
	);
}
