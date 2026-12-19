import { describe, expect, it } from 'vitest';
import { accentPair, contrast, dominantColor, parseHex, toHex, toOklch } from './color.ts';

describe('kontras', () => {
	it('sama dengan nilai acuan WCAG', () => {
		expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 1);
		expect(contrast('#777777', '#ffffff')).toBeCloseTo(4.48, 1);
	});
	it('mengubah hex bolak-balik tanpa bergeser', () => {
		for (const hex of ['#f2c14e', '#0b0e14', '#8f6200']) expect(toHex(parseHex(hex))).toBe(hex);
	});
});

describe('aksen karakter', () => {
	// Semua rona, termasuk kuning dan biru yang paling sulit, di permukaan terburuk kedua tema.
	const bases = Array.from({ length: 24 }, (_, i) => {
		const hue = (i / 24) * 360;
		const f = (n: number) => {
			const k = (n + hue / 30) % 12;
			return 0.5 - 0.5 * Math.max(-1, Math.min(k - 3, 9 - k, 1));
		};
		return toHex([f(0), f(8), f(4)]);
	});
	it.each([...bases, '#000000', '#ffffff', '#808080'])('terbaca di kedua tema untuk %s', (base) => {
		const pair = accentPair(base);
		for (const surface of ['#0b0e14', '#121722', '#1a2130', '#222b3d'])
			expect(contrast(pair.dark.accent, surface)).toBeGreaterThanOrEqual(4.5);
		for (const surface of ['#f3f0e8', '#ffffff', '#eae5d9', '#e0d9ca'])
			expect(contrast(pair.light.accent, surface)).toBeGreaterThanOrEqual(4.5);
		expect(contrast(pair.dark.onAccent, pair.dark.accent)).toBeGreaterThanOrEqual(4.5);
		expect(contrast(pair.light.onAccent, pair.light.accent)).toBeGreaterThanOrEqual(4.5);
	});
});

describe('warna dominan', () => {
	const fill = (parts: [string, number][]) => {
		const data: number[] = [];
		for (const [hex, count] of parts) {
			const [r, g, b] = parseHex(hex).map((c) => Math.round(c * 255));
			for (let i = 0; i < count; i++) data.push(r, g, b, 255);
		}
		return new Uint8ClampedArray(data);
	};
	const hueOf = (hex: string) => toOklch(parseHex(hex))[2];
	it('memilih warna khas, bukan kulit atau latar pucat', () => {
		const color = dominantColor(
			fill([
				['#f6dcc8', 500],
				['#f2f4f8', 400],
				['#101218', 300],
				['#c8283c', 120]
			])
		);
		expect(Math.abs(hueOf(color) - hueOf('#c8283c'))).toBeLessThan(0.2);
	});
	it('punya cadangan untuk gambar tanpa warna', () => {
		expect(
			dominantColor(
				fill([
					['#ffffff', 10],
					['#222222', 10]
				])
			)
		).toMatch(/^#[0-9a-f]{6}$/);
	});
});
