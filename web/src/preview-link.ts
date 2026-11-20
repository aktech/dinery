// The links a machine sends back for opening a preview. Only ever a link
// to the machine's own gate, never another site.

const LAN = /^http:\/\/[\d.]+:\d+\/__dine\/lan\?t=[0-9a-f]+$/;
const DOMAIN = /^https:\/\/(\d+)-([a-z0-9]+)\.((?:[a-z0-9-]+\.)+[a-z0-9-]+)\/__dine\/open\?t=[0-9a-f]+$/;

/** Whether `url` is a preview link the machine may send for `port` of sandbox `workspace`:
 * its home network gate, or the port's own host under the preview domain. */
export function isPreviewLink(url: string, workspace: string, port: number): boolean {
	if (LAN.test(url)) return true;
	const m = DOMAIN.exec(url);
	return !!m && m[1] === String(port) && m[2] === workspace;
}
