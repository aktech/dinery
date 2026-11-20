export type Recurrence =
	| { every: "weekday" | "day"; hour: number; minute: number }
	| { every: "week"; days: number[]; hour: number; minute: number }
	| { every: "month"; day: number; hour: number; minute: number }
	| { every: "hour"; minute: number }
	| { every: "minutes"; step: number }
	| { every: "custom"; cron: string };

export function toCron(r: Recurrence): string {
	switch (r.every) {
		case "weekday": return `${r.minute} ${r.hour} * * 1-5`;
		case "day": return `${r.minute} ${r.hour} * * *`;
		case "week": return `${r.minute} ${r.hour} * * ${[...r.days].sort((a, b) => a - b).join(",")}`;
		case "month": return `${r.minute} ${r.hour} ${r.day} * *`;
		case "hour": return `${r.minute} * * * *`;
		case "minutes": return `*/${r.step} * * * *`;
		case "custom": return r.cron;
	}
}

export function fromCron(cron: string): Recurrence {
	const custom: Recurrence = { every: "custom", cron };
	const f = cron.trim().split(/\s+/);
	if (f.length !== 5) return custom;
	const [mi, h, d, mo, w] = f;
	const num = (s: string, max: number) => (/^\d+$/.test(s) && Number(s) <= max ? Number(s) : null);
	if (/^\*\/\d+$/.test(mi) && h === "*" && d === "*" && mo === "*" && w === "*") {
		const step = Number(mi.slice(2));
		return step >= 1 && step <= 59 ? { every: "minutes", step } : custom;
	}
	const minute = num(mi, 59);
	if (minute === null || mo !== "*") return custom;
	if (h === "*" && d === "*" && w === "*") return { every: "hour", minute };
	const hour = num(h, 23);
	if (hour === null) return custom;
	if (d === "*" && w === "*") return { every: "day", hour, minute };
	if (d === "*" && w === "1-5") return { every: "weekday", hour, minute };
	if (d === "*" && /^[0-6](,[0-6])*$/.test(w)) return { every: "week", days: w.split(",").map(Number), hour, minute };
	const day = num(d, 31);
	if (w === "*" && day !== null && day >= 1) return { every: "month", day, hour, minute };
	return custom;
}

const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const at = (h: number, m: number) => `${h}:${String(m).padStart(2, "0")}`;

export function describe(cron: string): string {
	const r = fromCron(cron);
	switch (r.every) {
		case "weekday": return `Every weekday at ${at(r.hour, r.minute)}`;
		case "day": return `Every day at ${at(r.hour, r.minute)}`;
		case "week": {
			const names = [...r.days].sort((a, b) => a - b).map((d) => DAYS[d]);
			const list = names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : names[0];
			return `Every ${list} at ${at(r.hour, r.minute)}`;
		}
		case "month": return `On day ${r.day} of every month at ${at(r.hour, r.minute)}`;
		case "hour": return `Every hour at :${String(r.minute).padStart(2, "0")}`;
		case "minutes": return `Every ${r.step} minutes`;
		case "custom": return `Cron ${r.cron}`;
	}
}
