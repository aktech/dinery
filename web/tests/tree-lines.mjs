// Shared by the browser scripts: the tree lines under a group (tree.css), as
// sentences of what is wrong. Pass to page.evaluate with
// { list, head: [ancestor, icon] }: every shown `list` is a group's children,
// and its header's icon is `icon` inside the list's closest `ancestor`.
// A child's branch is its ::before (a rounded elbow off the line), the line
// down past a child to the next is its ::after.

/** Faults of every shown tree under `list`; `seen` counts the groups measured. */
export function treeFaults({ list, head: [ancestor, icon] }) {
	const bad = [];
	let seen = 0;
	const px = (n) => Math.round(n * 10) / 10;
	for (const ul of document.querySelectorAll(list)) {
		if (!ul.checkVisibility() || ul.getBoundingClientRect().height === 0) continue;
		const kids = [...ul.children].filter((k) => k.checkVisibility() && k.getBoundingClientRect().height > 0);
		if (!kids.length) continue;
		const mark = ul.closest(ancestor)?.querySelector(icon)?.getBoundingClientRect();
		const name = `${ancestor} "${ul.closest(ancestor)?.textContent.trim().slice(0, 24)}"`;
		if (!mark) {
			bad.push(`${name}: no header icon ${icon}`);
			continue;
		}
		seen++;
		const lineX = mark.left + mark.width / 2;
		const segments = [];
		// A header whose height varies starts the line under its icon and clips it at its foot (tree.css .tree-from).
		const from = ul.closest(ancestor).querySelector(icon);
		const fa = getComputedStyle(from, "::after");
		if (fa.content !== "none" && fa.display !== "none") {
			const clip = [...(function* up(e) { for (; e; e = e.parentElement) yield e; })(from.parentElement)].find((e) => getComputedStyle(e).overflowY !== "visible");
			const top = mark.top + parseFloat(fa.top);
			const fx = mark.left + parseFloat(fa.left);
			if (Math.abs(fx + 0.5 - lineX) > 1) bad.push(`${name}: the line under the header's icon is at x ${px(fx + 0.5)}, the icon's middle at ${px(lineX)}`);
			segments.push({ top, bottom: Math.min(top + parseFloat(fa.height), clip ? clip.getBoundingClientRect().bottom : Infinity) });
		}
		let lastElbow = null;
		kids.forEach((k, i) => {
			const r = k.getBoundingClientRect();
			const b = getComputedStyle(k, "::before");
			const a = getComputedStyle(k, "::after");
			if (b.content === "none" || parseFloat(b.borderLeftWidth) < 1 || parseFloat(b.borderBottomWidth) < 1 || parseFloat(b.borderBottomLeftRadius) < 8) {
				bad.push(`${name}: child ${i + 1} has no rounded elbow (a curve of 8px or more)`);
				return;
			}
			const elbow = { x: r.left + parseFloat(b.left), top: r.top + parseFloat(b.top), bottom: r.top + parseFloat(b.top) + parseFloat(b.height), width: parseFloat(b.width) };
			// The line is 1px wide, so its middle is half a pixel in.
			if (Math.abs(elbow.x + 0.5 - lineX) > 1) bad.push(`${name}: child ${i + 1}'s branch starts at x ${px(elbow.x + 0.5)}, the line under the header's icon at ${px(lineX)}`);
			if (elbow.width < 6) bad.push(`${name}: child ${i + 1}'s branch is ${px(elbow.width)}px long`);
			if (parseFloat(b.borderBottomWidth) > 1 || parseFloat(b.borderLeftWidth) > 1) bad.push(`${name}: child ${i + 1}'s lines are thicker than 1px`);
			segments.push({ top: elbow.top, bottom: elbow.bottom });
			lastElbow = elbow;
			const last = i === kids.length - 1;
			if (last && a.content !== "none" && a.display !== "none" && parseFloat(a.height) > 0) bad.push(`${name}: the line runs on below the last child's elbow`);
			if (!last) {
				if (a.content === "none" || parseFloat(a.width) < 1) {
					bad.push(`${name}: the line stops at child ${i + 1}`);
					return;
				}
				const ax = r.left + parseFloat(a.left);
				if (Math.abs(ax - elbow.x) > 0.5) bad.push(`${name}: the line past child ${i + 1} is at x ${px(ax)}, its branch at ${px(elbow.x)}`);
				segments.push({ top: r.top + parseFloat(a.top), bottom: r.top + parseFloat(a.top) + parseFloat(a.height) });
			}
		});
		if (!lastElbow) continue;
		segments.sort((p, q) => p.top - q.top);
		const top = segments[0].top;
		if (top < mark.bottom - 0.5 || top > mark.bottom + 8) bad.push(`${name}: the line starts at ${px(top)}, ${px(top - mark.bottom)}px under the header's icon`);
		let reach = segments[0].bottom;
		for (const s of segments.slice(1)) {
			if (s.top > reach + 0.5) bad.push(`${name}: the line has a gap from ${px(reach)} to ${px(s.top)}`);
			reach = Math.max(reach, s.bottom);
		}
		// The line ends in the last child's elbow: nothing of it dangles below.
		if (Math.abs(reach - lastElbow.bottom) > 1) bad.push(`${name}: the line ends at ${px(reach)}, the last child's elbow at ${px(lastElbow.bottom)}`);
	}
	return { bad, seen };
}
