import { describe, expect, it } from 'vitest';
import { formatDuration, formatTotal } from './format.ts';
import { i18n } from './i18n/index.svelte.ts';

describe('formatDuration', () => {
	it.each([
		[0, '0:00'],
		[187_000, '3:07'],
		[3_723_000, '1:02:03'],
		[59_999, '0:59'],
		[null, '0:00'],
		[-5, '0:00'],
		[Number.NaN, '0:00']
	])('%s menjadi %s', (ms, text) => {
		expect(formatDuration(ms)).toBe(text);
	});
});

describe('formatTotal', () => {
	it.each([
		[25_000, '25 dtk'],
		[60_000, '1 mnt'],
		[2_880_000, '48 mnt'],
		[4_320_000, '1 j 12 mnt']
	])('%s menjadi %s', (ms, text) => {
		i18n.locale = 'id';
		expect(formatTotal(ms)).toBe(text);
	});
});
