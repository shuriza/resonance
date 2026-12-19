// Warna aksen per karakter. Rona diambil dari gambar, lalu terang-gelapnya dicari di ruang OKLCH
// sampai kontrasnya memenuhi WCAG AA di atas permukaan paling terang (tema malam) dan paling gelap
// (tema siang) yang dipakai aplikasi. Nilai permukaan sama dengan token di routes/layout.css.

export interface AccentTokens {
	accent: string;
	onAccent: string;
}

export interface AccentPair {
	dark: AccentTokens;
	light: AccentTokens;
}

type Rgb = [number, number, number];

const DARK_SURFACE = '#222b3d';
const LIGHT_SURFACE = '#e0d9ca';
const MIN_CONTRAST = 4.5;

export function parseHex(hex: string): Rgb {
	const value = hex.replace('#', '');
	return [0, 2, 4].map((i) => parseInt(value.slice(i, i + 2), 16) / 255) as Rgb;
}

export function toHex(rgb: Rgb): string {
	return `#${rgb
		.map((c) =>
			Math.round(Math.min(1, Math.max(0, c)) * 255)
				.toString(16)
				.padStart(2, '0')
		)
		.join('')}`;
}

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toGamma = (c: number) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);

/** sRGB 0..1 menjadi OKLCH: terang (0..1), kroma, rona (radian). */
export function toOklch([r, g, b]: Rgb): [number, number, number] {
	const [lr, lg, lb] = [toLinear(r), toLinear(g), toLinear(b)];
	const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
	const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
	const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
	const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
	const bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
	return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, Math.hypot(a, bb), Math.atan2(bb, a)];
}

function fromOklch(lightness: number, chroma: number, hue: number): Rgb {
	const a = chroma * Math.cos(hue);
	const b = chroma * Math.sin(hue);
	const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
	const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
	const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
	return [
		toGamma(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
		toGamma(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
		toGamma(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s)
	];
}

/** Warna OKLCH terdekat yang masih bisa ditampilkan layar sRGB, dengan menurunkan kroma. */
function inGamut(lightness: number, chroma: number, hue: number): string {
	for (let c = chroma; c > 0; c -= 0.004) {
		const rgb = fromOklch(lightness, c, hue);
		if (rgb.every((v) => v >= -0.001 && v <= 1.001)) return toHex(rgb);
	}
	return toHex(fromOklch(lightness, 0, hue));
}

function luminance(hex: string): number {
	const [r, g, b] = parseHex(hex).map(toLinear);
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Rasio kontras WCAG 2. */
export function contrast(a: string, b: string): number {
	const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
	return (hi + 0.05) / (lo + 0.05);
}

/** Pasangan aksen untuk kedua tema dari satu warna dasar. */
export function accentPair(base: string): AccentPair {
	const [, baseChroma, hue] = toOklch(parseHex(base));
	const chroma = Math.min(0.16, Math.max(0.05, baseChroma));
	let dark = inGamut(0.8, chroma, hue);
	for (let l = 0.8; l <= 0.96 && contrast(dark, DARK_SURFACE) < MIN_CONTRAST; l += 0.01) dark = inGamut(l, chroma, hue);
	let light = inGamut(0.52, chroma, hue);
	for (let l = 0.52; l >= 0.2 && contrast(light, LIGHT_SURFACE) < MIN_CONTRAST; l -= 0.01) light = inGamut(l, chroma, hue);
	return {
		dark: { accent: dark, onAccent: inGamut(0.18, Math.min(chroma, 0.04), hue) },
		light: { accent: light, onAccent: '#ffffff' }
	};
}

/** Warna paling mencolok dari piksel RGBA. Kulit dan area pucat nyaris tidak dihitung, karena
 * bobotnya kuadrat dari kroma. */
export function dominantColor(pixels: Uint8ClampedArray | Uint8Array): string {
	const BINS = 36;
	const weight = new Float64Array(BINS);
	const samples: [number, number, number, number][] = [];
	for (let i = 0; i + 3 < pixels.length; i += 4) {
		if (pixels[i + 3] < 128) continue;
		const [l, c, h] = toOklch([pixels[i] / 255, pixels[i + 1] / 255, pixels[i + 2] / 255]);
		if (l < 0.25 || l > 0.93 || c < 0.03) continue;
		const bin = Math.floor(((h + Math.PI) / (2 * Math.PI)) * BINS) % BINS;
		const w = c * c;
		weight[bin] += w;
		samples.push([bin, w, c, h]);
	}
	if (!samples.length) return '#8fa3c8';
	const smoothed = weight.map((w, i) => w + 0.6 * (weight[(i + 1) % BINS] + weight[(i + BINS - 1) % BINS]));
	const best = smoothed.indexOf(Math.max(...smoothed));
	let x = 0;
	let y = 0;
	let chroma = 0;
	let total = 0;
	for (const [bin, w, c, h] of samples) {
		const distance = Math.min(Math.abs(bin - best), BINS - Math.abs(bin - best));
		if (distance > 1) continue;
		x += w * Math.cos(h);
		y += w * Math.sin(h);
		chroma += w * c;
		total += w;
	}
	return inGamut(0.7, chroma / total, Math.atan2(y, x));
}
