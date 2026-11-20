// Where this device's secret key lives: the iPhone app's Keychain (ios/), the
// Mac app's Keychain (desktop/), or web storage in a browser and the Linux
// desktop app.

const SECRET = "dine.secret";

export interface NativeKeychain {
	get(): Promise<string | null>;
	set(secret: string): Promise<void>;
	remove(): Promise<void>;
}

type WebStorage = Pick<Storage, "getItem" | "setItem" | "removeItem">;

export interface DeviceKeyStore {
	get(): Promise<string | null>;
	set(secret: string): Promise<void>;
	remove(): Promise<void>;
}

export function deviceKeyStore(keychain: NativeKeychain | null, web: WebStorage): DeviceKeyStore {
	if (!keychain) {
		return {
			get: async () => web.getItem(SECRET),
			set: async (s) => web.setItem(SECRET, s),
			remove: async () => web.removeItem(SECRET),
		};
	}
	return {
		async get() {
			const kept = await keychain.get();
			const left = web.getItem(SECRET);
			if (!kept && left) await keychain.set(left);
			web.removeItem(SECRET);
			return kept ?? left;
		},
		set: (s) => keychain.set(s),
		remove: () => keychain.remove(),
	};
}
