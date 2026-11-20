// The Share control: a button that says who has the item, and a dialog
// to choose, for everyone or each person listed, no access, use (view or
// run) or edit. The machine enforces it; this only asks for it.

import { useEffect, useState } from "preact/hooks";
import type { Dine } from "./dine";
import type { MachineInfo, Role } from "./types";
import { useMe } from "./use-me";
import { Dialog } from "./dialog";
import { Segmented } from "./segmented";
import { Button, Icon } from "./ui";
import { EVERYONE, accessOf, itemKey, itemShared, others, setAccess, shareChanges, shareLine, type Access } from "./share-view.ts";
import type { ProfileChange, ProfileShare, ShareItem } from "./types";
import type { ShareWith } from "./types";
import "./share.css";

/** The people one may share with, and whether one owns an item whose owner is `owner` (an email; null: the fleet owner), as `machine` says. */
export function usePeople(dine: Dine, machine: MachineInfo | undefined): { people: string[]; owns: (owner: string | null | undefined) => boolean } {
	const me = useMe(dine, machine);
	const [users, setUsers] = useState<Record<string, Role> | undefined>(undefined);
	useEffect(() => {
		if (machine) void dine.request(machine, { op: "profile_get" }).then((r) => r.result === "profile" && setUsers(r.profile.users), () => {});
	}, [machine?.id]);
	const owner = (who: string | null | undefined) => !who || users?.[who] === "owner";
	return {
		people: others(users, me?.email ?? null),
		// The fleet owner's things are every owner-role person's (and a device's).
		owns: (o) => me !== null && (o === me.email || (owner(o) && (me.email === null || me.role === "owner"))),
	};
}

/** `useWord`: what someone it is shared with may do, "view" or "run". `oneAccess`: every person gets the same access (a profile share). */
export function ShareButton({ what, value, people, useWord, oneAccess, disabled, onSave }: { what: string; value: ShareWith[]; people: string[]; useWord: "use" | "run"; oneAccess?: boolean; disabled?: boolean; onSave: (v: ShareWith[]) => Promise<boolean> }) {
	const [open, setOpen] = useState(false);
	const line = shareLine(value);
	return (
		<>
			<Button class="btn-quiet share-button" disabled={disabled} onClick={() => setOpen(true)} icon={Icon.share} title={value.length ? `Shared with ${line}` : "Not shared"} aria-label={`Share ${what}`}>
				{value.length ? "Shared" : "Share"}
			</Button>
			{open && (
				<ShareDialog what={what} value={value} people={people} useWord={useWord} oneAccess={oneAccess} onClose={() => setOpen(false)} onSave={async (v) => {
						if (await onSave(v)) setOpen(false);
					}}
				/>
			)}
		</>
	);
}

export function ShareDialog({ what, value, people, useWord, oneAccess, onClose, onSave }: { what: string; value: ShareWith[]; people: string[]; useWord: "use" | "run"; oneAccess?: boolean; onClose: () => void; onSave: (v: ShareWith[]) => Promise<void> }) {
	const [draft, setDraft] = useState<ShareWith[]>(value);
	const [busy, setBusy] = useState(false);
	const id = "share-dialog";
	const options = [
		{ value: "none" as Access, label: "No access" },
		{ value: "use" as Access, label: `Can ${useWord}` },
		{ value: "edit" as Access, label: "Can edit" },
	];
	const set = (who: string, a: Access) =>
		setDraft((d) => {
			const next = setAccess(d, who, a);
			// A profile share gives everyone it names the same access.
			return oneAccess && a !== "none" ? next.map((x) => ({ ...x, edit: a === "edit" })) : next;
		});
	const everyone = accessOf(draft, EVERYONE);
	return (
		<Dialog titleId={`${id}-title`} leadId={`${id}-lead`} class="share-dialog" onClose={onClose}>
			<h2 id={`${id}-title`}>Share {what}</h2>
			<p id={`${id}-lead`} class="lead">
				Private until you share it. People you share it with see it under Shared with you{useWord === "run" ? " and run it as themselves, with their own credentials" : ""}.
			</p>
			<ul class="share-list">
				<li>
					<span class="share-who">
						<Icon.users size={18} />
						<strong>Everyone</strong>
					</span>
					<Segmented label="Access for everyone" value={everyone} options={options} onChange={(a) => set(EVERYONE, a)} />
				</li>
				{people.map((who) => (
					<li key={who}>
						<span class="share-who">
							<Icon.user size={18} />
							<span>{who}</span>
						</span>
						<Segmented label={`Access for ${who}`} value={everyone !== "none" && accessOf(draft, who) === "none" ? everyone : accessOf(draft, who)} options={options} onChange={(a) => set(who, a)} />
					</li>
				))}
			</ul>
			{people.length === 0 && <p class="hint">Nobody else is on the list yet. Add people in Settings, Users.</p>}
			{oneAccess && <p class="hint">Everyone you share it with gets the same access.</p>}
			<div class="bulk-dialog-foot">
				<Button class="dialog-initial" onClick={onClose} icon={Icon.close}>
					Cancel
				</Button>
				<Button
					busy={busy}
					onClick={async () => {
						setBusy(true);
						try {
							await onSave(draft);
						} finally {
							setBusy(false);
						}
					}}
					icon={Icon.check}
				>
					Save
				</Button>
			</div>
		</Dialog>
	);
}

/** Picked items of the profile, to share several at once. */
export interface Pick {
	picked: ReadonlySet<string>;
	toggle: (key: string) => void;
}

/** One item's own controls: a box to pick it, and its Share button. */
export function ItemPick({ item, name, pick, shares, people, busy, change }: { item: ShareItem; name: string; pick: Pick; shares: readonly ProfileShare[] | undefined; people: string[]; busy: boolean; change: (...c: ProfileChange[]) => Promise<boolean> }) {
	const key = itemKey(item);
	return (
		<span class="item-pick">
			<input type="checkbox" class="pick-box" aria-label={`Select ${name}`} checked={pick.picked.has(key)} onChange={() => pick.toggle(key)} />
			<ShareButton what={name} useWord="use" oneAccess value={itemShared(shares, item)} people={people} disabled={busy} onSave={(v) => change(...shareChanges([key], v))} />
		</span>
	);
}

/** Shown while items are picked: how many, and Share selected. */
export function PickBar({ pick, people, busy, clear, change }: { pick: Pick; people: string[]; busy: boolean; clear: () => void; change: (...c: ProfileChange[]) => Promise<boolean> }) {
	const [open, setOpen] = useState(false);
	const n = pick.picked.size;
	if (n === 0) return null;
	return (
		<div class="pick-bar" role="region" aria-label="Selected items">
			<span>{n === 1 ? "1 item selected" : `${n} items selected`}</span>
			<Button class="btn-quiet" onClick={clear} icon={Icon.close}>
				Clear
			</Button>
			<Button disabled={busy} onClick={() => setOpen(true)} icon={Icon.share}>
				Share selected
			</Button>
			{open && (
				<ShareDialog
					what={n === 1 ? "1 item" : `${n} items`}
					value={[]}
					people={people}
					useWord="use"
					oneAccess
					onClose={() => setOpen(false)}
					onSave={async (v) => {
						if (await change(...shareChanges([...pick.picked], v))) {
							setOpen(false);
							clear();
						}
					}}
				/>
			)}
		</div>
	);
}
