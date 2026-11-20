// Runs before the page in the Mac app's window (desktop/src/macos.rs).
(() => {
	// Tells the page it runs in the Mac app (web/src/shell.ts).
	window.__DINE_MAC__ = true;

	// WKWebView has no web notifications: this Notification shows them in
	// the Notification Center (src/notify.rs), with the same tag replacing,
	// and runs onclick when one is clicked. web/src/dine.ts uses it as is.
	const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
	const shown = new Map();
	class MacNotification {
		static permission = "default";
		static async requestPermission() {
			MacNotification.permission = await invoke("notify_permission");
			return MacNotification.permission;
		}
		constructor(title, options = {}) {
			this.title = title;
			this.body = options.body ?? "";
			this.tag = options.tag || `n-${Date.now()}-${Math.random()}`;
			this.onclick = null;
			shown.delete(this.tag);
			shown.set(this.tag, this);
			// Clicks on old ones need not reach the page; keep the last 100.
			if (shown.size > 100) shown.delete(shown.keys().next().value);
			void invoke("notify", { title: String(title), body: String(this.body), tag: this.tag });
		}
		close() {
			shown.delete(this.tag);
		}
	}
	window.Notification = MacNotification;
	window.__dineNotificationClick = (tag) => {
		const n = shown.get(tag);
		if (n && typeof n.onclick === "function") n.onclick.call(n, new Event("click"));
	};

	// The page draws under the hidden title bar; web/src/mac-app.css leaves
	// room for the traffic lights.
	const mark = () => document.documentElement.classList.add("mac-app");
	if (document.documentElement) mark();
	else document.addEventListener("readystatechange", mark, { once: true });

	// The bars along the top move the window, as a title bar does, and a
	// double click zooms it. Tauri's drag script (data-tauri-drag-region)
	// does the moving and leaves buttons, links and fields to work; this
	// marks the bars as they are pressed, since the page draws them anew.
	// "deep": anywhere in the bar; "": only the bare element, not its items.
	// A menu, dialog or scrim opened from a bar is not part of it: pressing
	// there closes it, so the bar is unmarked for that press.
	const ATTR = "data-tauri-drag-region";
	const DEEP = ".page-bar, .top";
	const BARE = "#side-nav, #side-nav .brand";
	const OVER = '[role="menu"], [role="dialog"], [role="listbox"], [class*="scrim"]';
	addEventListener(
		"mousedown",
		(e) => {
			const t = e.target instanceof Element ? e.target : null;
			if (!t) return;
			const bar = t.closest(DEEP);
			if (bar) {
				if (e.clientY <= bar.getBoundingClientRect().bottom && !t.closest(OVER)) bar.setAttribute(ATTR, "deep");
				else bar.removeAttribute(ATTR);
			}
			if (t.matches(BARE)) t.setAttribute(ATTR, "");
		},
		true,
	);
})();
