import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import type { MessageKey } from '#lib/i18n/index.svelte.ts';
import { toggleLike } from '#lib/commands.ts';
import { player } from '#lib/stores/player.svelte.ts';
import { settings } from '#lib/stores/settings.svelte.ts';
import { ui } from '#lib/stores/ui.svelte.ts';

export interface Shortcut {
	/** Nilai `KeyboardEvent.key` huruf kecil, dengan awalan `shift+` bila perlu. */
	keys: string[];
	/** Yang tampil di daftar pintasan. `spasi` diterjemahkan. */
	shown: string[];
	label: MessageKey;
	run: () => void;
}

let lastVolume = 0.8;

export function toggleMute() {
	if (player.snapshot.volume > 0) {
		lastVolume = player.snapshot.volume;
		player.setVolume(0);
	} else {
		player.setVolume(lastVolume || 0.8);
	}
}

function openSearch() {
	const field = document.querySelector<HTMLInputElement>('#cari');
	if (field) field.focus();
	else void goto(resolve('/(app)/cari'));
}

export const shortcuts: Shortcut[] = [
	{ keys: [' ', 'k'], shown: ['spasi', 'K'], label: 'shortcuts.toggle', run: () => player.toggle() },
	{ keys: ['n'], shown: ['N'], label: 'player.next', run: () => player.next() },
	{ keys: ['p'], shown: ['P'], label: 'player.previous', run: () => player.previous() },
	{ keys: ['arrowright'], shown: ['→'], label: 'shortcuts.forward', run: () => player.skip(5_000) },
	{ keys: ['arrowleft'], shown: ['←'], label: 'shortcuts.back', run: () => player.skip(-5_000) },
	// Panah atas dan bawah tanpa Shift tetap untuk menggulir halaman.
	{ keys: ['shift+arrowup'], shown: ['Shift + ↑'], label: 'shortcuts.volumeUp', run: () => player.setVolume(player.snapshot.volume + 0.05) },
	{ keys: ['shift+arrowdown'], shown: ['Shift + ↓'], label: 'shortcuts.volumeDown', run: () => player.setVolume(player.snapshot.volume - 0.05) },
	{ keys: ['m'], shown: ['M'], label: 'shortcuts.mute', run: toggleMute },
	{ keys: ['s'], shown: ['S'], label: 'common.shuffle', run: () => player.toggleShuffle() },
	{ keys: ['r'], shown: ['R'], label: 'shortcuts.repeat', run: () => player.cycleRepeat() },
	{ keys: ['l'], shown: ['L'], label: 'track.like', run: () => player.track && void toggleLike(player.track) },
	{ keys: ['q'], shown: ['Q'], label: 'player.queue', run: () => ui.toggleTab('queue') },
	{ keys: ['y'], shown: ['Y'], label: 'player.lyrics', run: () => ui.toggleTab('lyrics') },
	{
		keys: ['f'],
		shown: ['F'],
		label: 'shortcuts.full',
		run: () => (ui.nowPlayingOpen ? ui.closeNowPlaying() : player.track && ui.openNowPlaying())
	},
	{ keys: ['/'], shown: ['/'], label: 'nav.search', run: openSearch },
	{ keys: ['?', 'shift+?', 'shift+/'], shown: ['?'], label: 'shortcuts.title', run: () => (ui.shortcutsOpen = true) }
];

/** Elemen yang memakai tombol-tombol ini untuk dirinya sendiri. */
const TYPING = 'input:not([type="range"]), textarea, select, [contenteditable], [role="menu"], [role="listbox"], dialog';

export function onShortcut(event: KeyboardEvent) {
	if (event.ctrlKey || event.metaKey || event.altKey || event.defaultPrevented) return;
	const target = event.target as HTMLElement;
	if (target.closest?.(TYPING)) return;
	const key = event.key.toLowerCase();
	// Spasi dan Enter tetap menekan tombol yang sedang difokuskan; panah tetap menggeser penggeser.
	const onControl = target.closest?.('button, a, summary');
	if (onControl && (key === ' ' || key === 'enter')) return;
	if (target.closest?.('input, [role="tablist"]') && key.startsWith('arrow')) return;
	// Spasi satu-satunya yang tidak bisa dimatikan: ia bukan pintasan huruf.
	if (!settings.shortcuts && key !== ' ') return;
	const pressed = event.shiftKey ? `shift+${key}` : key;
	const found = shortcuts.find((shortcut) => shortcut.keys.includes(pressed) || (key === '?' && shortcut.keys.includes('?')));
	if (!found) return;
	event.preventDefault();
	found.run();
}
