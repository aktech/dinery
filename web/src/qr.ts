// A QR code (ISO/IEC 18004) for a short link: byte mode, error correction
// level M, the smallest version that fits, the mask with the lowest
// penalty. Written here rather than added as a dependency; qr.test.ts reads
// every size back with a real scanner (jsQR). The construction follows
// Project Nayuki's QR Code generator (MIT).

const FORMAT_BITS = 0; // level M's two format bits

// Per version (1..40, index 0 unused), level M.
const ECC_PER_BLOCK = [
	-1, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
];
const BLOCKS = [
	-1, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49,
];

export type Modules = boolean[][];

function rawDataModules(ver: number): number {
	let n = (16 * ver + 128) * ver + 64;
	if (ver >= 2) {
		const align = Math.floor(ver / 7) + 2;
		n -= (25 * align - 10) * align - 55;
		if (ver >= 7) n -= 36;
	}
	return n;
}

function dataCodewords(ver: number): number {
	return Math.floor(rawDataModules(ver) / 8) - ECC_PER_BLOCK[ver] * BLOCKS[ver];
}

function gfMul(x: number, y: number): number {
	let z = 0;
	for (let i = 7; i >= 0; i--) {
		z = (z << 1) ^ ((z >>> 7) * 0x11d);
		z ^= ((y >>> i) & 1) * x;
	}
	return z & 0xff;
}

function rsDivisor(degree: number): number[] {
	const r: number[] = new Array(degree - 1).fill(0);
	r.push(1);
	let root = 1;
	for (let i = 0; i < degree; i++) {
		for (let j = 0; j < r.length; j++) {
			r[j] = gfMul(r[j], root);
			if (j + 1 < r.length) r[j] ^= r[j + 1];
		}
		root = gfMul(root, 0x02);
	}
	return r;
}

function rsRemainder(data: number[], divisor: number[]): number[] {
	const r = divisor.map(() => 0);
	for (const b of data) {
		const factor = b ^ (r.shift() as number);
		r.push(0);
		divisor.forEach((c, i) => (r[i] ^= gfMul(c, factor)));
	}
	return r;
}

/** The data codewords with error correction, split into blocks and interleaved. */
function withEcc(data: number[], ver: number): number[] {
	const blocks = BLOCKS[ver];
	const eccLen = ECC_PER_BLOCK[ver];
	const raw = Math.floor(rawDataModules(ver) / 8);
	const short = blocks - (raw % blocks);
	const shortLen = Math.floor(raw / blocks);
	const divisor = rsDivisor(eccLen);
	const all: number[][] = [];
	for (let i = 0, k = 0; i < blocks; i++) {
		const dat = data.slice(k, k + shortLen - eccLen + (i < short ? 0 : 1));
		k += dat.length;
		const ecc = rsRemainder(dat, divisor);
		if (i < short) dat.push(0);
		all.push(dat.concat(ecc));
	}
	const out: number[] = [];
	for (let i = 0; i < all[0].length; i++)
		all.forEach((b, j) => {
			if (i !== shortLen - eccLen || j >= short) out.push(b[i]);
		});
	return out;
}

function alignmentPositions(ver: number, size: number): number[] {
	if (ver === 1) return [];
	const n = Math.floor(ver / 7) + 2;
	const step = ver === 32 ? 26 : Math.ceil((ver * 4 + 4) / (n * 2 - 2)) * 2;
	const r = [6];
	for (let pos = size - 7; r.length < n; pos -= step) r.splice(1, 0, pos);
	return r;
}

class Grid {
	readonly size: number;
	readonly m: Modules;
	readonly fn: boolean[][];
	constructor(size: number) {
		this.size = size;
		this.m = Array.from({ length: size }, () => new Array(size).fill(false));
		this.fn = Array.from({ length: size }, () => new Array(size).fill(false));
	}
	set(x: number, y: number, dark: boolean) {
		this.m[y][x] = dark;
		this.fn[y][x] = true;
	}
}

function drawFormat(g: Grid, mask: number) {
	const data = (FORMAT_BITS << 3) | mask;
	let rem = data;
	for (let i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >>> 9) * 0x537);
	const bits = ((data << 10) | rem) ^ 0x5412;
	const bit = (i: number) => ((bits >>> i) & 1) !== 0;
	for (let i = 0; i <= 5; i++) g.set(8, i, bit(i));
	g.set(8, 7, bit(6));
	g.set(8, 8, bit(7));
	g.set(7, 8, bit(8));
	for (let i = 9; i < 15; i++) g.set(14 - i, 8, bit(i));
	for (let i = 0; i < 8; i++) g.set(g.size - 1 - i, 8, bit(i));
	for (let i = 8; i < 15; i++) g.set(8, g.size - 15 + i, bit(i));
	g.set(8, g.size - 8, true);
}

function drawFunctionPatterns(g: Grid, ver: number) {
	const n = g.size;
	for (let i = 0; i < n; i++) {
		g.set(6, i, i % 2 === 0);
		g.set(i, 6, i % 2 === 0);
	}
	for (const [cx, cy] of [
		[3, 3],
		[n - 4, 3],
		[3, n - 4],
	])
		for (let dy = -4; dy <= 4; dy++)
			for (let dx = -4; dx <= 4; dx++) {
				const d = Math.max(Math.abs(dx), Math.abs(dy));
				const x = cx + dx;
				const y = cy + dy;
				if (x >= 0 && x < n && y >= 0 && y < n) g.set(x, y, d !== 2 && d !== 4);
			}
	const pos = alignmentPositions(ver, n);
	const last = pos.length - 1;
	pos.forEach((x, i) =>
		pos.forEach((y, j) => {
			if ((i === 0 && j === 0) || (i === 0 && j === last) || (i === last && j === 0)) return;
			for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) g.set(x + dx, y + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1);
		}),
	);
	drawFormat(g, 0);
	if (ver >= 7) {
		let rem = ver;
		for (let i = 0; i < 12; i++) rem = (rem << 1) ^ ((rem >>> 11) * 0x1f25);
		const bits = (ver << 12) | rem;
		for (let i = 0; i < 18; i++) {
			const dark = ((bits >>> i) & 1) !== 0;
			const a = n - 11 + (i % 3);
			const b = Math.floor(i / 3);
			g.set(a, b, dark);
			g.set(b, a, dark);
		}
	}
}

function drawCodewords(g: Grid, data: number[]) {
	const n = g.size;
	let i = 0;
	for (let right = n - 1; right >= 1; right -= 2) {
		if (right === 6) right = 5;
		for (let vert = 0; vert < n; vert++)
			for (let j = 0; j < 2; j++) {
				const x = right - j;
				const up = ((right + 1) & 2) === 0;
				const y = up ? n - 1 - vert : vert;
				if (!g.fn[y][x] && i < data.length * 8) {
					g.m[y][x] = ((data[i >>> 3] >>> (7 - (i & 7))) & 1) !== 0;
					i++;
				}
			}
	}
}

const MASKS: ((x: number, y: number) => boolean)[] = [
	(x, y) => (x + y) % 2 === 0,
	(_, y) => y % 2 === 0,
	(x) => x % 3 === 0,
	(x, y) => (x + y) % 3 === 0,
	(x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0,
	(x, y) => ((x * y) % 2) + ((x * y) % 3) === 0,
	(x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0,
	(x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
];

function applyMask(g: Grid, mask: number) {
	for (let y = 0; y < g.size; y++) for (let x = 0; x < g.size; x++) if (!g.fn[y][x] && MASKS[mask](x, y)) g.m[y][x] = !g.m[y][x];
}

/** How hard the code is to scan (runs, 2x2 blocks, dark balance; lower is better). */
function penalty(m: Modules): number {
	const n = m.length;
	let p = 0;
	for (let a = 0; a < n; a++)
		for (const line of [m[a], m.map((row) => row[a])]) {
			let run = 1;
			for (let i = 1; i <= n; i++) {
				if (i < n && line[i] === line[i - 1]) run++;
				else {
					if (run >= 5) p += run - 2;
					run = 1;
				}
			}
		}
	for (let y = 0; y + 1 < n; y++) for (let x = 0; x + 1 < n; x++) if (m[y][x] === m[y][x + 1] && m[y][x] === m[y + 1][x] && m[y][x] === m[y + 1][x + 1]) p += 3;
	const dark = m.flat().filter(Boolean).length;
	p += Math.floor(Math.abs(dark * 20 - n * n * 10) / (n * n)) * 10;
	return p;
}

/** The modules (true is dark) of the smallest level-M code that holds `text`. */
export function qr(text: string): Modules {
	const bytes = [...new TextEncoder().encode(text)];
	let ver = 1;
	const bitsFor = (v: number) => 4 + (v <= 9 ? 8 : 16) + bytes.length * 8;
	while (ver <= 40 && bitsFor(ver) > dataCodewords(ver) * 8) ver++;
	if (ver > 40) throw new Error("too long for a QR code");
	const cap = dataCodewords(ver) * 8;
	const bits: number[] = [];
	const put = (v: number, len: number) => {
		for (let i = len - 1; i >= 0; i--) bits.push((v >>> i) & 1);
	};
	put(0b0100, 4);
	put(bytes.length, ver <= 9 ? 8 : 16);
	for (const b of bytes) put(b, 8);
	put(0, Math.min(4, cap - bits.length));
	put(0, (8 - (bits.length % 8)) % 8);
	const data: number[] = [];
	for (let i = 0; i < bits.length; i += 8) data.push(bits.slice(i, i + 8).reduce((a, b) => (a << 1) | b, 0));
	for (let pad = 0xec; data.length < cap / 8; pad ^= 0xec ^ 0x11) data.push(pad);
	const codewords = withEcc(data, ver);
	const size = ver * 4 + 17;
	let best: Modules | null = null;
	let bestScore = Infinity;
	for (let mask = 0; mask < 8; mask++) {
		const g = new Grid(size);
		drawFunctionPatterns(g, ver);
		drawCodewords(g, codewords);
		applyMask(g, mask);
		drawFormat(g, mask);
		const score = penalty(g.m);
		if (score < bestScore) {
			best = g.m;
			bestScore = score;
		}
	}
	return best as Modules;
}

/** An SVG path of the dark modules, one unit square each, for a viewBox of the code's size. */
export function qrSvgPath(m: Modules): string {
	let d = "";
	m.forEach((row, y) => row.forEach((dark, x) => dark && (d += `M${x} ${y}h1v1h-1z`)));
	return d;
}
