import { afterEach, describe, expect, it } from 'vitest';
import { en, id } from './dict.ts';
import { errorText, i18n, t } from './index.svelte.ts';

type Node = { [key: string]: string | Node };

function leaves(node: Node, prefix = ''): Map<string, string> {
	const out = new Map<string, string>();
	for (const [key, value] of Object.entries(node)) {
		if (typeof value === 'string') out.set(prefix + key, value);
		else for (const [k, v] of leaves(value, `${prefix}${key}.`)) out.set(k, v);
	}
	return out;
}

/** Nama placeholder, tanpa bentuk jamaknya: `{n:song|songs}` dihitung sebagai `n`. */
const placeholders = (text: string) => [...new Set([...text.matchAll(/\{(\w+)/g)].map((m) => m[1]))].sort();

const indonesian = leaves(id);
const english = leaves(en as Node);

describe('kamus', () => {
	it('punya kunci yang sama di kedua bahasa', () => {
		expect([...english.keys()].sort()).toEqual([...indonesian.keys()].sort());
	});
	it('memakai placeholder yang sama di setiap teks', () => {
		const different = [...indonesian].filter(([key, text]) => placeholders(text).join() !== placeholders(english.get(key) ?? '').join());
		expect(different).toEqual([]);
	});
	it('tidak memuat teks kosong atau em dash', () => {
		const bad = [...indonesian, ...english].filter(([, text]) => !text.trim() || text.includes('—'));
		expect(bad).toEqual([]);
	});
});

describe('t', () => {
	afterEach(() => {
		i18n.locale = 'id';
	});
	it('mengisi placeholder dan memilih bentuk tunggal atau jamak', () => {
		i18n.locale = 'en';
		expect(t('common.tracks', { n: 1 })).toBe('1 song');
		expect(t('common.tracks', { n: 12 })).toBe('12 songs');
		i18n.locale = 'id';
		expect(t('common.tracks', { n: 1 })).toBe('1 lagu');
	});
	it('menerjemahkan kode galat dan punya cadangan untuk kode asing', () => {
		expect(errorText('network')).toBe(id.errors.network);
		expect(errorText('kode-baru-dari-server')).toBe(id.errors.generic);
		expect(errorText(null)).toBe(id.errors.generic);
	});
});
