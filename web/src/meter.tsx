// A meter: a 6px, fully rounded track with its fill. Every resource bar in the app is this one (Hosts cards, the
// agents list's memory, the agent's vitals, the host page, the sidebar's fleet card), so they all read alike.
import "./meter.css";
import { meterTone, meterWidth } from "./meter-view";

/**
 * `value` is a fraction of the track (null: nothing measured, an empty track). The fill takes the theme's colour,
 * amber from 80% and red from 95%; `steady` keeps it in the theme's colour (a count, not a resource running out);
 * `kind` draws what is promised rather than used ("promised" grey, "over" amber, past what there is).
 */
export function Meter({ value, steady, kind }: { value: number | null; steady?: boolean; kind?: "promised" | "over" }) {
	const tone = kind ?? (steady || value === null ? "ok" : meterTone(value));
	return (
		<span class="meter" aria-hidden="true">
			{value !== null && value > 0 && <i class={`meter-fill ${tone}`} style={{ width: meterWidth(value) }} />}
		</span>
	);
}
