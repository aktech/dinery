// A token connection's end date as a badge: neutral far off, a warning within
// a week, danger once it has passed; nothing when the token has none
// (cloudflare-view.ts `expiry`).

import { expiry } from "./cloudflare-view";
import "./connectors.css";

export function ExpiryBadge({ expires, now = Date.now() / 1000 }: { expires?: number; now?: number }) {
	const e = expiry(expires, now);
	if (!e) return null;
	const title = expires ? `Its token stops working ${new Date(expires * 1000).toLocaleString()}` : undefined;
	return (
		<span class={`badge conn-expiry is-${e.tone}`} title={title}>
			{e.text}
		</span>
	);
}
