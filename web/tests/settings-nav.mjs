// Shared by the browser scripts.

/** Opens a section of Settings in the running app, keeping its address (and a demo scenario) as the app does. */
export const settings = (page, section) => page.evaluate((s) => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "config", section: s }, replace: false } })), section);

/** Opens the signed-in person's Profile page. */
export const profile = (page) => page.evaluate(() => dispatchEvent(new CustomEvent("dine:go", { detail: { view: { name: "profile" }, replace: false } })));
