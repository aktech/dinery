// Signs test browsers in: the sign-in screen shows this device's key,
// and the script driving the test runs `dine device add` on the machine.
// The browser and the machines run in different places, so they meet in a
// shared directory: the browser writes `<tag>.req` (machine, key, name, one
// per line) and the host script adds that key to the named machine.
import { readFileSync, renameSync, writeFileSync } from "node:fs";

/**
 * Serves config.json with the machines from `dine web-config` (saved as
 * `file`), on top of whatever the app server sends.
 */
export async function useMachineConfig(ctx, file) {
	const web = JSON.parse(readFileSync(file, "utf8"));
	await ctx.route("**/config.json", async (r) => {
		const served = await r
			.fetch()
			.then((res) => res.json())
			.catch(() => ({}));
		await r.fulfill({ contentType: "application/json", body: JSON.stringify({ ...served, machines: web.machines }) });
	});
}

/**
 * From the sign-in screen: reads this device's key and name, checks the
 * command the screen shows, and asks for `dine device add` on `machine`.
 * The app notices by itself once the machine has added it. `shown` runs
 * while the screen still shows the command, before the machine is asked.
 */
export async function addDevice(page, dir, machine, tag, shown = async () => {}) {
	const panel = page.locator("[data-device-key]");
	await panel.waitFor();
	const key = await panel.getAttribute("data-device-key");
	const name = await panel.getAttribute("data-device-name");
	// The command sits folded under "Use a terminal instead": read it unrendered.
	const command = await panel.locator("code").textContent();
	const want = `dine device add ${key} --name "${name}"`;
	if (command.trim() !== want) throw new Error(`the sign-in screen shows "${command}", not "${want}"`);
	await shown();
	writeFileSync(`${dir}/${tag}.tmp`, `${machine}\n${key}\n${name}\n`);
	renameSync(`${dir}/${tag}.tmp`, `${dir}/${tag}.req`);
	return key;
}
