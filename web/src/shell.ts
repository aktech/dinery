// The desktop app (desktop/, Tauri) runs this same web app. These calls
// reach its native side; in a browser `desktop` is null.

interface Tauri {
	core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> };
}

const tauri: Tauri | null = typeof window === "undefined" ? null : ((window as unknown as { __TAURI__?: Tauri }).__TAURI__ ?? null);

/** The Mac app sets this before the page loads (desktop/macos/shell.js). */
const mac = tauri !== null && (window as unknown as { __DINE_MAC__?: boolean }).__DINE_MAC__ === true;

export const desktop = tauri && {
	/** Opens a web page or preview in the system browser. */
	openExternal: (url: string) => tauri.core.invoke<void>("open_external", { url }),
	/** Raises the window, for a clicked notification. */
	focus: () => tauri.core.invoke<void>("focus"),
	/** `~/.config/dine-desktop/config.json`, the desktop's own config.json. */
	config: () => tauri.core.invoke<unknown>("desktop_config"),
	/** The device key in the macOS Keychain (see device-key.ts); null on Linux, which keeps it in web storage. */
	keychain: mac
		? {
				get: () => tauri.core.invoke<string | null>("keychain_get"),
				set: (secret: string) => tauri.core.invoke<void>("keychain_set", { secret }),
				remove: () => tauri.core.invoke<void>("keychain_remove"),
			}
		: null,
};

// The iPhone app (ios/) runs this same web app in a WKWebView. Its native
// side answers `window.webkit.messageHandlers.dine.postMessage`; in a browser
// `ios` is null.

interface IosBridge {
	postMessage(body: Record<string, unknown>): Promise<unknown>;
}

const iosBridge: IosBridge | null =
	typeof window === "undefined" ? null : ((window as unknown as { webkit?: { messageHandlers?: { dine?: IosBridge } } }).webkit?.messageHandlers?.dine ?? null);

export const ios = iosBridge && {
	/** The device key, in the iOS Keychain (see device-key.ts). */
	keychain: {
		get: async () => ((await iosBridge.postMessage({ op: "key.get" })) as string | null | undefined) ?? null,
		set: async (secret: string) => void (await iosBridge.postMessage({ op: "key.set", secret })),
		remove: async () => void (await iosBridge.postMessage({ op: "key.remove" })),
	},
	/** Asks for permission and registers with APNs; resolves to the device token. */
	enablePush: async () => (await iosBridge.postMessage({ op: "push.enable" })) as string,
};
