// How a document names one of its own files (an image beside it): the same
// rules as crates/dine-proto artifacts::local_ref, from one list of cases
// (artifact-ref-cases.json), so the app finds exactly the files dine bundled.

/** The file `raw` names relative to the document's folder; "escapes" when it leaves that folder; null when it is not a local file. */
export function localRef(raw: string): string | null {
	const s = raw.trim().split(/[?#]/)[0];
	if (!s || s.startsWith("/") || s.includes("\\") || /^[A-Za-z][A-Za-z0-9+.-]*:/.test(s)) return null;
	const parts: string[] = [];
	for (const piece of s.split("/")) {
		let seg: string;
		try {
			seg = decodeURIComponent(piece);
		} catch {
			return null;
		}
		if (seg.includes("/") || seg.includes("\\") || /[\u0000-\u001f\u007f-\u009f]/.test(seg)) return null;
		if (seg === "" || seg === ".") continue;
		if (seg === "..") {
			if (!parts.pop()) return "escapes";
			continue;
		}
		parts.push(seg);
	}
	return parts.length ? parts.join("/") : null;
}
