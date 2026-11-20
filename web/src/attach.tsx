// Dropping, pasting and picking files: the drop zone, the paperclip
// button, upload progress, and the list of files a form will send.

import "./files.css";
import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { Paperclip, X } from "lucide-preact";
import { dragHasFiles, filesOf, sizeText, type Outgoing } from "./files";
import { Button, Icon } from "./ui";

/** Watches `el` for files dragged over it, dropped on it, or pasted while it
 * has focus. `dragging` is true while files hover over it. */
export function useFileDrop(el: { current: HTMLElement | null }, onFiles: (files: Outgoing[]) => void, opts: { paste?: boolean; enabled?: boolean } = {}) {
	const [dragging, setDragging] = useState(false);
	const cb = useRef(onFiles);
	cb.current = onFiles;
	const enabled = opts.enabled ?? true;
	useEffect(() => {
		const node = el.current;
		if (!node || !enabled) return;
		// Enter and leave fire for every child crossed: count them.
		let depth = 0;
		const enter = (e: DragEvent) => {
			if (!dragHasFiles(e.dataTransfer)) return;
			e.preventDefault();
			depth++;
			setDragging(true);
		};
		const over = (e: DragEvent) => {
			if (!dragHasFiles(e.dataTransfer)) return;
			e.preventDefault();
			e.dataTransfer!.dropEffect = "copy";
		};
		const leave = () => {
			depth = Math.max(0, depth - 1);
			if (depth === 0) setDragging(false);
		};
		const drop = (e: DragEvent) => {
			if (!dragHasFiles(e.dataTransfer)) return;
			e.preventDefault();
			e.stopPropagation();
			depth = 0;
			setDragging(false);
			const files = filesOf(e.dataTransfer!);
			if (files.length) cb.current(files);
		};
		// Capture, so the terminal's own textarea never sees a pasted image.
		const paste = (e: ClipboardEvent) => {
			if (!e.clipboardData) return;
			const files = filesOf(e.clipboardData);
			if (!files.length) return;
			e.preventDefault();
			e.stopPropagation();
			cb.current(files);
		};
		node.addEventListener("dragenter", enter);
		node.addEventListener("dragover", over);
		node.addEventListener("dragleave", leave);
		node.addEventListener("drop", drop);
		if (opts.paste) node.addEventListener("paste", paste, true);
		return () => {
			node.removeEventListener("dragenter", enter);
			node.removeEventListener("dragover", over);
			node.removeEventListener("dragleave", leave);
			node.removeEventListener("drop", drop);
			node.removeEventListener("paste", paste, true);
		};
	}, [el.current, enabled, opts.paste]);
	return dragging;
}

/** Covers its positioned parent while files hover over it. */
export function DropZone({ show, title, detail }: { show: boolean; title: string; detail: string }) {
	if (!show) return null;
	return (
		<div class="drop-zone" aria-hidden="true">
			<div class="drop-zone-card">
				<Paperclip size={22} />
				<strong>{title}</strong>
				<span>{detail}</span>
			</div>
		</div>
	);
}

/** A paperclip that opens the device's file picker (on a phone, photos and files). */
/** Opens the browser's file picker from anywhere (a menu item that closes as it is chosen): the picker's field lives on
 * the page only until it answers. */
export function pickFiles(onFiles: (files: Outgoing[]) => void) {
	const el = document.createElement("input");
	el.type = "file";
	el.multiple = true;
	el.hidden = true;
	const done = () => el.remove();
	el.addEventListener("change", () => {
		const files = el.files ? filesOf({ files: el.files }) : [];
		done();
		if (files.length) onFiles(files);
	});
	el.addEventListener("cancel", done);
	document.body.append(el);
	el.click();
}

export function AttachButton({ onFiles, class: cls, label = "Attach files", children, disabled }: { onFiles: (files: Outgoing[]) => void; class?: string; label?: string; children?: ComponentChildren; disabled?: boolean }) {
	const input = useRef<HTMLInputElement>(null);
	const pick = () => input.current?.click();
	return (
		<>
			{children ? (
				<Button type="button" class={cls} icon={Icon.attach} aria-label={label} title={label} disabled={disabled} onClick={pick}>
					{children}
				</Button>
			) : (
				<button type="button" class={cls ?? "icon-btn"} aria-label={label} title={label} disabled={disabled} onClick={pick}>
					<Icon.attach size={18} />
				</button>
			)}
			<input
				ref={input}
				type="file"
				multiple
				hidden
				onChange={(e) => {
					const el = e.currentTarget;
					const files = el.files ? filesOf({ files: el.files }) : [];
					// The same file picked again still fires a change.
					el.value = "";
					if (files.length) onFiles(files);
				}}
			/>
		</>
	);
}

/** Upload progress across every file of a drop. */
export function UploadProgress({ done, total, label }: { done: number; total: number; label: string }) {
	const pct = total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 100;
	return (
		<div class="upload-progress" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
			<span class="upload-progress-text">
				<strong>{label}</strong>
				<span>
					{sizeText(done)} of {sizeText(total)}
				</span>
			</span>
			<span class="upload-progress-bar">
				<span style={{ width: `${pct}%` }} />
			</span>
		</div>
	);
}

/** The files a form will send, each removable. */
export function AttachedFiles({ files, onRemove }: { files: { name: string; size: number }[]; onRemove: (i: number) => void }) {
	if (files.length === 0) return null;
	return (
		<ul class="attached" aria-label="Attached files">
			{files.map((f, i) => (
				<li key={`${f.name}-${i}`}>
					<Paperclip size={14} aria-hidden="true" />
					<span class="attached-name">{f.name}</span>
					<span class="attached-size">{sizeText(f.size)}</span>
					<button type="button" aria-label={`Remove ${f.name}`} onClick={() => onRemove(i)}>
						<X size={14} aria-hidden="true" />
					</button>
				</li>
			))}
		</ul>
	);
}
