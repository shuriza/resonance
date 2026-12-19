import { en, id } from './dict';

export type Locale = 'id' | 'en';

type Dict = typeof id;
type Leaves<T, P extends string = ''> = {
	[K in keyof T & string]: T[K] extends string ? `${P}${K}` : Leaves<T[K], `${P}${K}.`>;
}[keyof T & string];
export type MessageKey = Leaves<Dict>;

const dictionaries: Record<Locale, Dict> = { id, en: en as Dict };

const STORAGE_KEY = 'nada.locale';

const INDONESIAN_ZONES = ['Asia/Jakarta', 'Asia/Pontianak', 'Asia/Makassar', 'Asia/Jayapura'];

/** Pilihan tersimpan, lalu bahasa browser atau zona waktu Indonesia (banyak perangkat di Indonesia
 * memakai sistem berbahasa Inggris), selain itu Inggris. */
function initialLocale(): Locale {
	if (typeof localStorage !== 'undefined') {
		const saved = localStorage.getItem(STORAGE_KEY);
		if (saved === 'id' || saved === 'en') return saved;
	}
	if (typeof navigator === 'undefined') return 'id';
	const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
	return navigator.language?.toLowerCase().startsWith('id') || INDONESIAN_ZONES.includes(zone) ? 'id' : 'en';
}

export const i18n = $state({ locale: initialLocale() as Locale });

export function setLocale(locale: Locale) {
	i18n.locale = locale;
	localStorage.setItem(STORAGE_KEY, locale);
	document.documentElement.lang = locale;
}

function lookup(dict: Dict, key: string): string | undefined {
	let node: unknown = dict;
	for (const part of key.split('.')) {
		if (node && typeof node === 'object' && part in node) node = (node as Record<string, unknown>)[part];
		else return undefined;
	}
	return typeof node === 'string' ? node : undefined;
}

const PLACEHOLDER = /\{(\w+)(?::([^|}]*)\|([^}]*))?\}/g;

/** Terjemahkan kunci dan isi `{nama}` dari `params`. `{n:song|songs}` memilih bentuk tunggal atau
 * jamak menurut nilai `n`. Reaktif terhadap perubahan bahasa. */
export function t(key: MessageKey, params?: Record<string, string | number>): string {
	const text = lookup(dictionaries[i18n.locale], key) ?? lookup(id, key) ?? key;
	if (!params) return text;
	return text.replace(PLACEHOLDER, (whole, name: string, one?: string, many?: string) => {
		if (!(name in params)) return whole;
		const value = String(params[name]);
		return one === undefined ? value : value === '1' ? one : (many ?? '');
	});
}

/** Terjemahkan kode galat API atau pemutar; jatuh ke pesan umum bila kodenya belum dikenal. */
export function errorText(code: string | undefined | null): string {
	if (!code) return t('errors.generic');
	const text = lookup(dictionaries[i18n.locale], `errors.${code}`);
	return text ?? t('errors.generic');
}

export function hasMessage(key: string): boolean {
	return lookup(id, key) !== undefined;
}

export { dictionaries };
