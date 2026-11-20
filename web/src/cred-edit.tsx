// Edit on any credential or connected account row: a pencil beside its
// title (on hover, always on touch) opens its own name and tags inline. The
// page gives the save and the fleet's tags through CredEditProvider, so every
// kind of row gets the same control.

import type { ComponentChildren } from "preact";
import { createContext } from "preact";
import { useContext, useRef, useState } from "preact/hooks";
import { addTag, changes, shownName, suggestions } from "./cred-edit-logic";
import { allTags } from "./cred-tags";
import type { Dine } from "./dine";
import { TagBadges } from "./tag-badges";
import type { CredInfo, MachineInfo } from "./types";
import { Button, Icon, toast } from "./ui";

interface Edit {
	tags: string[];
	save: (c: CredInfo, label: string, tags: string[]) => Promise<boolean>;
}

const EditContext = createContext<Edit | null>(null);

/** Gives the rows under it Edit, saving on `machine` and calling `reload` after. */
export function CredEditProvider({ dine, machine, creds, reload, children }: { dine: Dine; machine: MachineInfo; creds: CredInfo[]; reload: () => Promise<unknown>; children: ComponentChildren }) {
	const save = async (c: CredInfo, label: string, tags: string[]) => {
		const name = c.id || c.name;
		const ch = changes(c, label, tags);
		try {
			if (ch.label !== undefined) {
				const r = await dine.request(machine, { op: "cred_rename", name, ...(ch.label ? { label: ch.label } : {}) });
				if (r.result === "error") throw new Error(r.message);
			}
			if (ch.tags) {
				const r = await dine.request(machine, { op: "cred_tags", name, tags: ch.tags });
				if (r.result === "error") throw new Error(r.message);
			}
			if (ch.label !== undefined || ch.tags) toast("Saved");
			await reload();
			return true;
		} catch (e) {
			const m = e instanceof Error ? e.message : String(e);
			toast(m.includes("unknown variant") ? `${machine.name} runs an older dine that cannot rename; update dine there.` : m, "bad");
			return false;
		}
	};
	return <EditContext.Provider value={{ tags: allTags(creds), save }}>{children}</EditContext.Provider>;
}

/**
 * A row's title and secondary line with its own name, its tags, the pencil
 * for its actions, and the editor while open (the row's `editor`). `fallback`
 * is what the row calls it otherwise.
 */
export function useCredEdit(c: CredInfo, fallback: string): { title: string; sub: string | null; tags: ComponentChildren; pencil: ComponentChildren; editor: ComponentChildren } {
	const edit = useContext(EditContext);
	const [open, setOpen] = useState(false);
	const named = shownName(c, fallback);
	const pencil =
		edit && !open ? (
			<button type="button" class="icon-btn cred-edit-btn" aria-label={`Edit the name and tags of ${named.title}`} title="Edit name and tags" onClick={() => setOpen(true)}>
				<Icon.pencil size={15} />
			</button>
		) : null;
	const editor = edit && open ? <CredEditor c={c} fallback={fallback} edit={edit} onClose={() => setOpen(false)} /> : null;
	return { title: named.title, sub: named.sub, tags: <TagBadges tags={c.tags} />, pencil, editor };
}

function CredEditor({ c, fallback, edit, onClose }: { c: CredInfo; fallback: string; edit: Edit; onClose: () => void }) {
	const [name, setName] = useState(c.label ?? "");
	const [tags, setTags] = useState<string[]>(c.tags ?? []);
	const [typed, setTyped] = useState("");
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	const tagInput = useRef<HTMLInputElement>(null);
	const offer = suggestions(typed, tags, edit.tags);
	const add = (t: string) => {
		const r = addTag(tags, t);
		if (r.error) return setError(r.error);
		setTags(r.tags!);
		setTyped("");
		setError(null);
		tagInput.current?.focus();
	};
	const save = async () => {
		// A tag typed but not added yet counts.
		let all = tags;
		if (typed.trim()) {
			const r = addTag(tags, typed);
			if (r.error) return setError(r.error);
			all = r.tags!;
		}
		setBusy(true);
		const ok = await edit.save(c, name, all);
		setBusy(false);
		if (ok) onClose();
	};
	const id = c.id || c.name;
	return (
		<div class="cred-edit" role="group" aria-label={`Name and tags of ${fallback}`} onKeyDown={(e) => e.key === "Escape" && onClose()}>
			<label class="cred-edit-field">
				<span class="cred-edit-label">Name</span>
				<input class="input" value={name} placeholder={fallback} maxLength={80} autoFocus onInput={(e) => setName(e.currentTarget.value)} onKeyDown={(e) => e.key === "Enter" && void save()} />
			</label>
			<div class="cred-edit-field">
				<label class="cred-edit-label" for={`tags-${id}`}>
					Tags
				</label>
				<div class="cred-edit-tags input">
					{tags.map((t) => (
						<span class="cred-edit-chip" key={t}>
							<TagBadges tags={[t]} />
							<button type="button" class="cred-edit-chip-x" aria-label={`Remove tag ${t}`} onClick={() => setTags(tags.filter((x) => x !== t))}>
								<Icon.close size={12} />
							</button>
						</span>
					))}
					<input
						id={`tags-${id}`}
						ref={tagInput}
						class="cred-edit-tag-input"
						value={typed}
						placeholder={tags.length ? "" : "work, personal"}
						autoCapitalize="off"
						spellcheck={false}
						onInput={(e) => {
							const v = e.currentTarget.value;
							if (/[,\s]$/.test(v)) add(v.slice(0, -1));
							else setTyped(v);
						}}
						onKeyDown={(e) => {
							if (e.key === "Enter") {
								e.preventDefault();
								if (typed.trim()) add(typed);
								else void save();
							} else if (e.key === "Backspace" && !typed && tags.length) setTags(tags.slice(0, -1));
						}}
					/>
				</div>
				{offer.length > 0 && (
					<div class="cred-edit-offer" aria-label="Existing tags">
						{offer.map((t) => (
							<button type="button" class="cred-edit-offer-btn" key={t} onClick={() => add(t)}>
								<TagBadges tags={[t]} />
							</button>
						))}
					</div>
				)}
			</div>
			{error && (
				<p class="error-text" role="alert">
					{error}
				</p>
			)}
			<div class="cred-edit-actions">
				<Button type="button" class="btn-quiet" disabled={busy} onClick={onClose}>
					Cancel
				</Button>
				<Button type="button" class="btn-primary" busy={busy} disabled={busy} onClick={() => void save()}>
					Save
				</Button>
			</div>
		</div>
	);
}
