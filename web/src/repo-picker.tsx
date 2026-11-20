// The Repository field of New agent: pick from the account's GitHub
// repositories, or paste any https:// address. Several become chips.
// Typing is a search; an address is checked only once it leaves the field
// (Enter, a space, or leaving it). Plain words left there name empty projects.

import { useEffect, useRef, useState } from "preact/hooks";
import { badRepo, chipAvatar, draftNames, lookupName, moveActive, optionMeta, ownerAvatar, repoName, repoOptions, takeAddresses, withHttps, type RecentStart, type RepoList } from "./repos";
import type { RepoInfo } from "./types";
import { OptionRow } from "./combobox";
import { Face } from "./avatar-view";
import { Button, Icon } from "./ui";

/** The owner's avatar in a row, in CSS pixels; GitHub is asked for twice that, for sharp screens. */
const AVATAR_PX = 20;

export function RepoPicker({ chosen, draft, onChange, list, recent, lookup }: { chosen: string[]; draft: string; onChange: (chosen: string[], draft: string) => void; list: RepoList; recent: RecentStart[]; lookup: (name: string) => Promise<RepoInfo | null> }) {
	const [open, setOpen] = useState(false);
	const [active, setActive] = useState(-1);
	// Enter or leaving the field since the last keystroke: only then does the field say what is left in it.
	const [checked, setChecked] = useState(false);
	// Repositories found on GitHub by their typed owner/name, missing from the list.
	const [found, setFound] = useState<RepoInfo[]>([]);
	const listRef = useRef<HTMLDivElement>(null);
	const ready = list.state === "ready";
	const repos = ready ? [...list.repos, ...found] : [];
	const options = ready ? repoOptions({ repos, recent, query: draft, chosen }) : [];
	const missing = ready ? lookupName(draft, repos) : null;

	useEffect(() => {
		if (!missing) return;
		let stale = false;
		const timer = setTimeout(() => void lookup(missing).then((r) => !stale && r && setFound((f) => [...f, r])), 300);
		return () => {
			stale = true;
			clearTimeout(timer);
		};
	}, [missing]);
	const shown = open && ready && options.length > 0;
	const now = Date.now();

	useEffect(() => {
		listRef.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
	}, [active]);

	const add = (url: string) => {
		onChange([...new Set([...chosen, url])], "");
		setActive(-1);
		setOpen(false);
	};
	/** Moves every address typed into chips, and says what the plain words left will do. */
	const commit = () => {
		const { add, rest } = takeAddresses(draft, repos, true);
		if (add.length) onChange([...new Set([...chosen, ...add])], rest);
		setChecked(true);
	};
	// Only chips are checked: the field itself is a search.
	const bad = badRepo(chosen.join(" "));
	const fixed = bad ? withHttps(bad) : null;
	const names = checked ? draftNames(draft) : [];
	const matchless = ready && names.length > 0 && repoOptions({ repos, recent, query: draft, chosen }).length === 0;

	return (
		<div class="field">
			<label for="repo"><Icon.repo size={14} /> Repository</label>
			{chosen.length > 0 && (
				<ul class="chips" aria-label="Chosen repositories">
					{chosen.map((u) => (
						<li key={u} class="chip repo-chip">
							<Face image={chipAvatar(u, repos, AVATAR_PX * 2)} email={repoName(u).split("/")[0]} size={AVATAR_PX} lazy />
							{repoName(u)}
							<button type="button" aria-label={`Remove ${repoName(u)}`} onClick={() => onChange(chosen.filter((x) => x !== u), draft)}>
								<Icon.close size={16} />
							</button>
						</li>
					))}
				</ul>
			)}
			<div class="repo-pick">
				<input
					id="repo"
					class="input"
					type="text"
					inputMode="url"
					autoCapitalize="off"
					autoCorrect="off"
					autoComplete="off"
					spellcheck={false}
					placeholder={ready ? "Search your repositories or paste an address" : "https://github.com/owner/repo"}
					value={draft}
					aria-invalid={bad ? true : undefined}
					aria-describedby="repo-hint"
					{...(ready ? { role: "combobox", "aria-expanded": shown, "aria-controls": "repo-options", "aria-autocomplete": "list", "aria-activedescendant": shown && active >= 0 ? `repo-opt-${active}` : undefined } : {})}
					onInput={(e) => {
						const { add, rest } = takeAddresses(e.currentTarget.value, repos, false);
						onChange([...new Set([...chosen, ...add])], rest);
						setActive(rest.trim() ? 0 : -1);
						setOpen(true);
						setChecked(false);
					}}
					onFocus={() => setOpen(true)}
					onBlur={() => {
						setOpen(false);
						commit();
					}}
					onClick={() => setOpen(true)}
					onKeyDown={(e) => {
						if (e.key === "ArrowDown" || e.key === "ArrowUp") {
							if (!ready) return;
							e.preventDefault();
							setOpen(true);
							setActive(moveActive(active, options.length, e.key));
						} else if (e.key === "Enter" && shown && options[active]) {
							// Picking is not starting; a second Enter, with nothing highlighted, submits.
							e.preventDefault();
							e.stopPropagation();
							add(options[active].url);
						} else if (e.key === "Enter" && draft.trim() && !checked) {
							// The first Enter checks what was typed; the next one, unchanged, starts.
							e.preventDefault();
							e.stopPropagation();
							setOpen(false);
							commit();
						} else if (e.key === "Escape" && shown) {
							e.preventDefault();
							setOpen(false);
						} else if (e.key === "Backspace" && !draft && chosen.length > 0) {
							onChange(chosen.slice(0, -1), "");
						}
					}}
				/>
				{shown && (
					<div class="repo-list" id="repo-options" role="listbox" aria-label="Your repositories" ref={listRef}>
						{options.map((o, i) => (
							<OptionRow key={o.url} id={`repo-opt-${i}`} o={{ value: o.url, label: o.name, meta: optionMeta(o, now) }} active={i === active} onPick={() => add(o.url)} onHover={() => setActive(i)} lead={<Face image={ownerAvatar(o.avatar, AVATAR_PX * 2)} email={o.name.split("/")[0]} size={AVATAR_PX} lazy />}>
								{o.private && <small class="repo-mark">private</small>}
								{o.fork && <small class="repo-mark">fork</small>}
								{o.archived && <small class="repo-mark">archived</small>}
								{o.recent && <small class="repo-mark">recent</small>}
							</OptionRow>
						))}
					</div>
				)}
			</div>
			{!ready && recent.length > 0 && (
				<div class="chips" role="group" aria-label="Recent repositories">
					{recent.slice(0, 6).map(({ url: u }) => (
						<button type="button" key={u} class="chip" aria-pressed={chosen.includes(u)} onClick={() => (chosen.includes(u) ? onChange(chosen.filter((x) => x !== u), draft) : onChange([...chosen, u], draft))}>
							{repoName(u)}
						</button>
					))}
				</div>
			)}
			{bad ? (
				<div class="field-error" id="repo-hint">
					<p>
						<Icon.alert size={16} />
						<span>
							<span class="mono">{bad}</span> is not an https:// address.
						</span>
					</p>
					{fixed && (
						<Button type="button" class="fix-btn" onClick={() => onChange(chosen.map((u) => (u === bad ? fixed : u)), draft === bad ? fixed : draft)}>
							Use <span class="mono">{fixed}</span>
						</Button>
					)}
				</div>
			) : (
				<p class="hint" id="repo-hint">
					{list.state === "loading" ? "Loading your GitHub repositories… " : list.state === "off" ? `${list.hint} ` : list.loading ? "Pick from your GitHub repositories (updating), or paste any https:// address. " : "Pick from your GitHub repositories, or paste any https:// address. "}
					{names.length > 0 ? `${matchless ? `No repository matches ${names.join(" ")}. ` : ""}Starting makes ${names.length === 1 ? "a new, empty project" : "new, empty projects"} named ${names.join(", ")}. ` : "Leave empty for a new, empty project. "}
					For several, add one after another; each is cloned side by side.
				</p>
			)}
		</div>
	);
}
