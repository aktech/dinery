// A person's avatar: their picture, or their initials on their colour.

import type { JSX } from "preact";
import { useEffect, useState } from "preact/hooks";
import { avatarColors, avatarFace, currentAvatar, ensureAvatar, knownUserAvatar, onAvatar, onUserAvatar, userAvatar, type AvatarData } from "./avatar";
import type { Dine } from "./dine";

/** The avatar dined found for the signed-in person (null: none), kept current as machines come online. */
export function useAvatar(dine: Dine): AvatarData | null {
	const [, tick] = useState(0);
	useEffect(() => {
		const again = () => void ensureAvatar(dine);
		again();
		const offA = onAvatar(() => (tick((n) => n + 1), again()));
		const offD = dine.subscribe(again);
		return () => (offA(), offD());
	}, [dine]);
	return currentAvatar() ?? null;
}

/** The picture, or the initials when there is none or it fails to load. Decorative: the email or name is always written beside it. `lazy` waits until it scrolls into view. */
export function Face({ image, email, name, size, class: cls = "", lazy = false }: { image: string | null; email: string; name?: string | null; size: number; class?: string; lazy?: boolean }) {
	const [failed, setFailed] = useState(false);
	useEffect(() => setFailed(false), [image]);
	const face = avatarFace(image, failed, email, name);
	const box = { "--av-size": `${size}px` } as JSX.CSSProperties;
	if (face.kind === "image") return <img class={`user-avatar ${cls}`} style={box} src={face.src} alt="" width={size} height={size} loading={lazy ? "lazy" : undefined} decoding="async" referrerpolicy="no-referrer" onError={() => setFailed(true)} />;
	const { light, dark } = avatarColors(face.hue);
	return (
		<span class={`user-avatar ${cls}`} aria-hidden="true" style={{ ...box, "--av-bg": light.bg, "--av-fg": light.fg, "--av-bg-d": dark.bg, "--av-fg-d": dark.fg } as JSX.CSSProperties}>
			{/* Below 24px two letters do not fit: the first one only. */}
			{size < 24 ? [...face.letters][0] : face.letters}
		</span>
	);
}

/** A listed person's avatar, by email; dined is asked once per page load. */
export function UserAvatar({ dine, email, name, size, class: cls }: { dine: Dine; email: string; name?: string | null; size: number; class?: string }) {
	const [image, setImage] = useState<string | null>(knownUserAvatar(email) ?? null);
	useEffect(() => {
		let live = true;
		const load = () => void userAvatar(dine, email).then((img) => live && setImage(img));
		load();
		const offU = onUserAvatar(() => live && setImage(knownUserAvatar(email) ?? null));
		// Not asked while every machine was offline: ask once one is online.
		const offD = dine.subscribe(() => knownUserAvatar(email) === undefined && load());
		return () => ((live = false), offU(), offD());
	}, [dine, email]);
	return <Face image={image} email={email} name={name} size={size} class={cls} />;
}
