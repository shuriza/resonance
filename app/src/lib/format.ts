import { i18n, t, type MessageKey } from '#lib/i18n/index.svelte.ts';

/** 187000 → "3:07"; 3723000 → "1:02:03". */
export function formatDuration(ms: number | null | undefined): string {
	if (ms == null || !Number.isFinite(ms) || ms < 0) return '0:00';
	const total = Math.floor(ms / 1000);
	const h = Math.floor(total / 3600);
	const m = Math.floor((total % 3600) / 60);
	const s = total % 60;
	const ss = String(s).padStart(2, '0');
	return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}

/** Durasi total album atau playlist: "25 dtk", "48 mnt", "1 j 12 mnt". */
export function formatTotal(ms: number): string {
	if (ms < 60000) return t('common.seconds', { n: Math.round(ms / 1000) });
	const minutes = Math.round(ms / 60000);
	if (minutes < 60) return t('common.minutes', { n: minutes });
	return t('common.hoursMinutes', { h: Math.floor(minutes / 60), m: minutes % 60 });
}

function localeTag(): string {
	return i18n.locale === 'id' ? 'id-ID' : 'en-GB';
}

export function formatDate(iso: string | Date): string {
	const date = typeof iso === 'string' ? new Date(iso) : iso;
	return date.toLocaleDateString(localeTag(), { day: 'numeric', month: 'short', year: 'numeric' });
}

/** "Sabtu, 19 Desember 2026". */
export function formatLongDate(date: Date): string {
	return date.toLocaleDateString(localeTag(), { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
}

/** Hari dengan sapaan sendiri, `bulan-tanggal`. */
const SPECIAL_DAYS: Record<string, MessageKey> = {
	'1-1': 'home.newYear',
	// Hari Musik Nasional, tanggal lahir W.R. Supratman.
	'3-9': 'home.musicDay',
	'8-17': 'home.independenceDay'
};

/** Sapaan beranda menurut tanggal, lalu jam. */
export function greetingKey(date: Date): MessageKey {
	const special = SPECIAL_DAYS[`${date.getMonth() + 1}-${date.getDate()}`];
	if (special) return special;
	const hour = date.getHours();
	if (hour < 4 || hour >= 19) return 'home.night';
	return hour < 11 ? 'home.morning' : hour < 15 ? 'home.afternoon' : 'home.evening';
}

/** "2 jam yang lalu", "kemarin". */
export function formatAgo(at: number, now = Date.now()): string {
	const relative = new Intl.RelativeTimeFormat(localeTag(), { numeric: 'auto' });
	const minutes = Math.round((at - now) / 60_000);
	if (Math.abs(minutes) < 60) return relative.format(minutes, 'minute');
	const hours = Math.round(minutes / 60);
	if (Math.abs(hours) < 24) return relative.format(hours, 'hour');
	const days = Math.round(hours / 24);
	return Math.abs(days) < 30 ? relative.format(days, 'day') : formatDate(new Date(at));
}

export function formatDateTime(iso: string | Date): string {
	const date = typeof iso === 'string' ? new Date(iso) : iso;
	return date.toLocaleString(localeTag(), { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });
}

export function formatNumber(n: number): string {
	return n.toLocaleString(localeTag());
}

export function year(iso: string): string {
	return String(new Date(iso).getFullYear());
}
