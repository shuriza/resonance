<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import Artwork from '../Artwork.svelte';
	import Brand from '../Brand.svelte';
	import Icon from '../Icon.svelte';
	import { browse, isActive, libraryHref, libraryItem, localItem, settingsItem, type NavItem } from './nav.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { collection } from '#lib/stores/collection.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { albumHref, artistHref, playlistHref } from '#lib/tracks.ts';

	// Navigasi di atas, koleksi pengguna di bawahnya. Di layar sedang keduanya menyempit jadi ikon dan
	// sampul.
	type Filter = 'all' | 'playlist' | 'album' | 'artist';
	let filter = $state<Filter>('all');

	interface Entry {
		key: string;
		type: Exclude<Filter, 'all'>;
		href: string;
		title: string;
		subtitle: string;
		image?: string;
		at: number;
	}

	const entries = $derived.by(() => {
		void i18n.locale;
		const own: Entry[] = collection.playlists.map((playlist) => ({
			key: `lokal:${playlist.id}`,
			type: 'playlist',
			href: resolve('/(app)/pustaka/playlist/[id]', { id: playlist.id }),
			title: playlist.title,
			subtitle: t('common.tracks', { n: playlist.tracks.length }),
			image: playlist.tracks[0]?.artworkUrl,
			at: playlist.updatedAt
		}));
		const links = { album: albumHref, playlist: playlistHref, artist: artistHref };
		const keys = { album: 'album', playlist: 'playlist', artist: 'artis' };
		const saved: Entry[] = collection.saved.map((item) => ({
			key: `${keys[item.type]}:${item.id}`,
			type: item.type,
			href: links[item.type](item.id),
			title: item.title,
			subtitle: item.subtitle ?? t(`common.${item.type}`),
			image: item.image,
			at: item.at
		}));
		return [...own, ...saved].sort((a, b) => b.at - a.at);
	});
	const kinds = $derived(new Set(entries.map((entry) => entry.type)));
	const visible = $derived(filter === 'all' || !kinds.has(filter) ? entries : entries.filter((entry) => entry.type === filter));
	const studio = $derived.by(() => {
		const items: NavItem[] = [];
		if (auth.signedIn) items.push({ href: resolve('/(app)/studio'), label: 'nav.artistStudio', icon: 'mic' });
		if (auth.isAdmin) items.push({ href: resolve('/(app)/moderasi'), label: 'nav.moderation', icon: 'shield' });
		return items;
	});
	const likedHref = libraryHref('favorit');
</script>

{#snippet link(item: NavItem)}
	{@const active = isActive(item, page.url.pathname)}
	<li>
		<a
			href={item.href}
			aria-current={active ? 'page' : undefined}
			title={t(item.label)}
			class="relative flex min-h-11 items-center justify-center gap-3 px-3 hover:bg-surface-2 hover:text-text lg:justify-start {active
				? 'bg-surface-2 font-semibold text-text'
				: 'text-dim'}"
		>
			{#if active}<span class="diamond absolute left-0.5" aria-hidden="true"></span>{/if}
			<Icon name={item.icon} />
			<span class="sr-only lg:not-sr-only lg:truncate">{t(item.label)}</span>
		</a>
	</li>
{/snippet}

<nav aria-label={t('nav.main')} class="hidden h-full w-20 flex-none flex-col border-r border-line bg-surface md:flex lg:w-64">
	<a href={resolve('/(app)')} class="flex h-16 flex-none items-center justify-center lg:justify-start lg:px-5">
		<Brand compact />
	</a>
	<ul class="flex-none px-3">
		{#each browse as item (item.href)}{@render link(item)}{/each}
		{#if localItem}{@render link(localItem)}{/if}
		{#each studio as item (item.href)}{@render link(item)}{/each}
	</ul>

	<div class="mt-3 flex min-h-0 flex-1 flex-col border-t border-line pt-2">
		<div class="flex flex-none items-center justify-center px-3 lg:justify-between">
			<a
				href={libraryItem.href}
				aria-current={page.url.pathname === libraryItem.href ? 'page' : undefined}
				class="flex min-h-11 items-center gap-3 px-3 font-semibold hover:bg-surface-2 {isActive(libraryItem, page.url.pathname)
					? 'text-text'
					: 'text-dim hover:text-text'}"
				title={t('nav.library')}
			>
				<Icon name="library" /><span class="sr-only lg:not-sr-only">{t('nav.library')}</span>
			</a>
			<a href={resolve('/(app)/impor')} class="icon-btn max-lg:hidden" aria-label={t('import.title')} title={t('import.title')}>
				<Icon name="link" size={18} />
			</a>
		</div>
		{#if kinds.size > 1}
			<div class="flex flex-none flex-wrap gap-1 px-4 pb-1 max-lg:hidden" role="group" aria-label={t('library.filter')}>
				{#each ['all', 'playlist', 'album', 'artist'] as const as kind (kind)}
					{#if kind === 'all' || kinds.has(kind)}
						<button type="button" class="chip" aria-pressed={filter === kind} onclick={() => (filter = kind)}>
							{t(kind === 'all' ? 'search.all' : `common.${kind}`)}
						</button>
					{/if}
				{/each}
			</div>
		{/if}
		<ul class="min-h-0 flex-1 overflow-y-auto px-3 pb-2">
			<li>
				<a
					href={likedHref}
					aria-current={page.url.pathname === likedHref ? 'page' : undefined}
					title={t('library.liked')}
					class="entry {page.url.pathname === likedHref ? 'bg-surface-2' : ''}"
				>
					<span class="grid h-11 w-11 flex-none place-items-center bg-surface-3 text-accent"><Icon name="heartFill" size={18} /></span>
					<span class="sr-only lg:not-sr-only lg:min-w-0">
						<span class="block truncate text-sm font-medium {player.isContext('suka') ? 'text-accent' : ''}">{t('library.liked')}</span>
						<span class="block truncate text-xs text-dim">{t('common.tracks', { n: collection.liked.length })}</span>
					</span>
				</a>
			</li>
			{#each visible as entry (entry.key)}
				<li>
					<a
						href={entry.href}
						aria-current={page.url.pathname === entry.href ? 'page' : undefined}
						title={entry.title}
						class="entry {page.url.pathname === entry.href ? 'bg-surface-2' : ''}"
					>
						<Artwork
							src={entry.image}
							seed={entry.title}
							size={44}
							corner={entry.type === 'artist' ? 0 : 4}
							class="w-11 flex-none {entry.type === 'artist' ? 'rounded-full' : ''}"
						/>
						<span class="sr-only lg:not-sr-only lg:min-w-0">
							<span class="block truncate text-sm font-medium {player.isContext(entry.key) ? 'text-accent' : ''}">{entry.title}</span>
							<span class="block truncate text-xs text-dim">{entry.subtitle}</span>
						</span>
					</a>
				</li>
			{:else}
				<li class="px-3 py-2 text-sm text-dim max-lg:hidden">
					{t('library.sidebarEmpty')}
					<a href={resolve('/(app)/impor')} class="underline underline-offset-4 hover:text-text">{t('import.action')}</a>
				</li>
			{/each}
		</ul>
	</div>

	<ul class="flex-none border-t border-line p-3">{@render link(settingsItem)}</ul>
</nav>

<style>
	.entry {
		display: flex;
		min-height: 3.5rem;
		align-items: center;
		justify-content: center;
		gap: 0.75rem;
		padding: 0.375rem;
	}
	.entry:hover {
		background: var(--surface-2);
	}
	@media (min-width: 1024px) {
		.entry {
			justify-content: flex-start;
		}
	}
</style>
