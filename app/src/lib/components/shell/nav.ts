import { resolve } from '$app/paths';
import type { IconName } from '#lib/components/Icon.svelte';
import type { MessageKey } from '#lib/i18n/index.svelte.ts';
import { supportsLocalFiles } from '#lib/platform.ts';

export interface NavItem {
	href: string;
	label: MessageKey;
	icon: IconName;
	/** Hanya aktif di alamat ini persis, bukan di halaman di bawahnya. */
	exact?: boolean;
}

export const browse: NavItem[] = [
	{ href: resolve('/(app)'), label: 'nav.home', icon: 'home', exact: true },
	{ href: resolve('/(app)/cari'), label: 'nav.search', icon: 'search' },
	{ href: resolve('/(app)/tangga-lagu'), label: 'nav.charts', icon: 'chart' }
];

export type LibraryTab = 'favorit' | 'tersimpan' | 'riwayat' | 'statistik';
export const libraryHref = (tab?: LibraryTab) => resolve('/(app)/pustaka/[[tab=pustaka]]', { tab });

export const libraryItem: NavItem = { href: libraryHref(), label: 'nav.library', icon: 'library' };
export const localItem: NavItem | null = supportsLocalFiles ? { href: resolve('/(app)/lokal'), label: 'nav.local', icon: 'folder' } : null;
export const settingsItem: NavItem = { href: resolve('/(app)/pengaturan'), label: 'nav.settings', icon: 'settings' };

export function isActive(item: NavItem, path: string): boolean {
	return path === item.href || (!item.exact && path.startsWith(`${item.href}/`));
}
