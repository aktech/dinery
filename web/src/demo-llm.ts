// The demo agent's own words: a small model running in the visitor's browser answers what they type at the demo
// terminal's input bar. This file is the part with no browser in it: what the model is told, how its streamed words
// are drawn as Claude Code draws a reply, and what happens when it cannot run.

export type ChatMessage = { role: "system" | "user" | "assistant"; content: string };

/** The model, as the demo terminal sees it. */
export interface DemoModel {
	/** Gets the model ready, once; `progress` hears the bytes downloaded so far and in all. Throws if it cannot run. */
	load(progress: (loaded: number, total: number) => void): Promise<void>;
	/** Writes a reply to `messages`, handing each piece of text to `text` as it comes. */
	generate(messages: ChatMessage[], text: (piece: string) => void): Promise<void>;
}

/** Who the demo agent is, what it has done in the demo's transcript, and what it may say. */
export function systemPrompt(migrated: boolean): string {
	return [
		"You are a coding agent, like Claude Code, running in a dinery sandbox: a microVM on the user's own machine. You are the agent in the demo on dinery's landing page.",
		"You are working in /workspace/api-server, the repo acme/api-server. The task: migrate the billing tables to the new schema. So far you read db/schema.sql, found the invoices table stores amounts as floats, wrote migrations/0004_billing_cents.sql to move them to integer cents and backfill the existing rows, ran make test (billing and invoices pass) and opened pull request 42.",
		migrated
			? "The user said yes, so you ran the migration on staging (2,418 invoices now in cents) and the smoke test: checkout totals match to the cent."
			: "You asked the user whether to run the migration against staging now, and are waiting for a yes.",
		"This is a demo: you have no real tools, files or network here. Never claim to have run, read, changed or checked anything beyond what is written above. If asked to do something, say plainly that this demo cannot do it, and what you would do in a real session.",
		"Answer in one to three short sentences of plain text, with no markdown, lists or code blocks. Stay in character.",
	].join("\n");
}

const coral = (s: string) => `\x1b[38;5;209m${s}\x1b[0m`;
const dim = (s: string) => `\x1b[2m${s}\x1b[0m`;

/** The download's progress on one line that fits the terminal, so redrawing it in place works. */
function loadingLine(cols: number, loaded: number, total: number): string {
	const mb = (n: number) => Math.round(n / 1e6);
	const says = [`Loading a small model in your browser, ${mb(loaded)} MB of ${mb(total)} MB`, `Loading a small model, ${mb(loaded)} MB of ${mb(total)} MB`];
	return says.find((s) => [...s].length < cols) ?? `Loading the model, ${mb(loaded)}/${mb(total)} MB`;
}

/** One visitor's conversation with the demo agent in one terminal. */
export class DemoChat {
	private model: DemoModel;
	private cols: number;
	/** Ready once loaded (only the first message waits for it); failed once it could not run here. */
	private state: "new" | "ready" | "failed" = "new";
	/** What was said so far, the visitor's turns and the agent's. */
	private history: ChatMessage[] = [];
	constructor(model: DemoModel, cols: number) {
		this.model = model;
		this.cols = cols;
	}

	/** Answers `said`, handing what the terminal should print to `out`. False when the model could not answer, so the
	 * terminal answers with its scripted reply instead. */
	async turn(said: string, out: (s: string) => void, migrated = false): Promise<boolean> {
		if (this.state === "failed") return false;
		let reply = "";
		try {
			if (this.state === "new") {
				let shown = "";
				await this.model.load((loaded, total) => {
					const line = loadingLine(this.cols, loaded, total);
					if (line !== shown) out(`\r\x1b[2K${dim(line)}`);
					shown = line;
				});
				out("\r\x1b[2K");
				this.state = "ready";
			}
			out(`${coral("●")} `);
			const wrap = new Wrap(this.cols, out);
			// The last two exchanges and this message: a small model's context is short and every token costs time.
			const history: ChatMessage[] = [...this.history.slice(-4), { role: "user", content: said }];
			await this.model.generate([{ role: "system", content: systemPrompt(migrated) }, ...history], (piece) => {
				reply += piece;
				wrap.add(piece);
			});
			wrap.end();
			out("\r\n");
			this.history = [...history, { role: "assistant", content: reply.trim() }];
			return true;
		} catch {
			// Said once, in one dim line; from then on the scripted replies answer without trying again.
			this.state = "failed";
			out(`\r\x1b[2K${reply ? "\r\n" : ""}${dim("The model could not run in this browser, so the demo's scripted reply answers.")}\r\n\r\n`);
			return !!reply;
		}
	}
}

/** Streamed text drawn as Claude Code draws a reply: after the bullet, broken at spaces to the terminal's width, each
 * further line indented two columns to sit under the first. A word shows once it is whole. */
class Wrap {
	private cols: number;
	private out: (s: string) => void;
	private col = 2;
	private word = "";
	private space = false;
	constructor(cols: number, out: (s: string) => void) {
		this.cols = Math.max(cols, 12);
		this.out = out;
	}
	add(text: string) {
		for (const c of text) {
			if (c === "\n") {
				this.flush();
				this.out("\r\n");
				this.col = 0;
				this.space = false;
			} else if (/\s/.test(c)) {
				this.flush();
				this.space = this.col > 2;
			} else this.word += c;
		}
	}
	end() {
		this.flush();
	}
	private flush() {
		let chars = [...this.word];
		this.word = "";
		while (chars.length) {
			if (this.col === 0) {
				this.out("  ");
				this.col = 2;
			} else if (this.col + (this.space ? 1 : 0) + Math.min(chars.length, this.cols - 2) > this.cols) {
				this.out("\r\n  ");
				this.col = 2;
			} else if (this.space) {
				this.out(" ");
				this.col++;
			}
			this.space = false;
			// A word wider than a whole line is cut where the line ends.
			const fit = chars.slice(0, this.cols - this.col);
			this.out(fit.join(""));
			this.col += fit.length;
			chars = chars.slice(fit.length);
		}
	}
}

/** What the browser tells of the device it runs on. */
export type Device = { userAgent: string; deviceMemory?: number; maxTouchPoints: number };

/** Whether this device can hold the model without the tab being killed. A phone must say it has 6 GB or more
 * (Chrome tells; Safari does not, so an iPhone or iPad keeps the scripted reply); a computer must not say it has
 * under 4 GB. */
export function modelFits(d: Device): boolean {
	const phone = /Android|iPhone|iPad|iPod|Mobi/i.test(d.userAgent) || (/Macintosh/.test(d.userAgent) && d.maxTouchPoints > 1);
	if (phone) return (d.deviceMemory ?? 0) >= 6;
	return d.deviceMemory === undefined || d.deviceMemory >= 4;
}
