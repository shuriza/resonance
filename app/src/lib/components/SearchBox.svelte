<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import Artwork from './Artwork.svelte';
	import Icon from './Icon.svelte';
	import { playTrack } from '#lib/commands.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { searches } from '#lib/stores/searches.svelte.ts';
	import { albumHref, artistHref, fromYouTube, playlistHref } from '#lib/tracks.ts';
	import { ytApi, type YtItem, type YtSuggestions } from '#lib/yt/api.ts';

	// Kolom cari dengan saran saat mengetik (pola combobox ARIA): fokus tetap di kolom, panah memilih
	// saran, Enter membukanya.
	let { value, onSearch }: { value: string; onSearch: (query: string) => void } = $props();

	let text = $state('');
	let open = $state(false);
	let active = $state(-1);
	let found = $state.raw<YtSuggestions>({ queries: [], items: [] });
	let input: HTMLInputElement | undefined = $state();
	let request: AbortController | undefined;
	let timer: ReturnType<typeof setTimeout> | undefined;

	$effect(() => {
		text = value;
	});

	onMount(() => {
		// Di ponsel, membuka halaman ini tidak langsung menaikkan keyboard dan menutupi genre.
		if (!value && matchMedia('(pointer: fine)').matches) input?.focus();
		return () => request?.abort();
	});

	type Option = { kind: 'query'; query: string; past: boolean } | { kind: 'item'; item: YtItem };

	const options = $derived.by((): Option[] => {
		const query = text.trim().toLowerCase();
		const past = searches.items.filter((item) => item.toLowerCase().startsWith(query)).slice(0, query ? 3 : 8);
		const known = new Set(past.map((item) => item.toLowerCase()));
		const fresh = query ? found.queries.filter((item) => !known.has(item.toLowerCase())).slice(0, 6) : [];
		return [
			...past.map((item): Option => ({ kind: 'query', query: item, past: true })),
			...fresh.map((item): Option => ({ kind: 'query', query: item, past: false })),
			...(query ? found.items.slice(0, 4).map((item): Option => ({ kind: 'item', item })) : [])
		];
	});

	function onInput() {
		open = true;
		active = -1;
		clearTimeout(timer);
		request?.abort();
		const query = text.trim();
		if (!query) return (found = { queries: [], items: [] });
		timer = setTimeout(async () => {
			request = new AbortController();
			const { signal } = request;
			// Saran yang gagal tidak perlu mengganggu; Enter tetap mencari.
			const next = await ytApi.suggest(query, signal).catch(() => null);
			if (next && !signal.aborted) found = next;
		}, 140);
	}

	function submit(query: string) {
		const clean = query.trim();
		if (!clean) return;
		text = clean;
		close();
		searches.add(clean);
		onSearch(clean);
	}

	function close() {
		clearTimeout(timer);
		request?.abort();
		open = false;
		active = -1;
	}

	function choose(option: Option) {
		if (option.kind === 'query') return submit(option.query);
		close();
		const { item } = option;
		if (item.type === 'track') playTrack(fromYouTube(item));
		else if (item.type === 'album') void goto(albumHref(item.id));
		else if (item.type === 'artist') void goto(artistHref(item.id));
		else void goto(playlistHref(item.id));
	}

	function onKeydown(event: KeyboardEvent) {
		if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			event.preventDefault();
			open = true;
			const count = options.length + 1;
			active = ((active + 1 + (event.key === 'ArrowDown' ? 1 : -1) + count) % count) - 1;
		} else if (event.key === 'Enter') {
			event.preventDefault();
			const option = options[active];
			if (open && option) choose(option);
			else submit(text);
		} else if (event.key === 'Escape') {
			if (open) close();
			else {
				text = '';
				onSearch('');
			}
		}
	}

	const describe = (item: YtItem) =>
		item.type === 'artist'
			? t('common.artist')
			: item.type === 'playlist'
				? t('common.playlist')
				: [t(item.type === 'album' ? 'common.album' : item.video ? 'common.video' : 'common.track'), ...item.artists.map((a) => a.name)].join(
						' • '
					);
	const expanded = $derived(open && options.length > 0);
</script>

<form role="search" class="relative max-w-2xl" onsubmit={(event) => (event.preventDefault(), submit(text))}>
	<label for="cari" class="sr-only">{t('search.label')}</label>
	<Icon name="search" class="pointer-events-none absolute top-3.5 left-3 text-dim" />
	<input
		bind:this={input}
		id="cari"
		type="text"
		inputmode="search"
		enterkeyhint="search"
		class="field h-12 pr-12 pl-11 text-lg"
		bind:value={text}
		oninput={onInput}
		onfocus={() => (open = !text.trim() && searches.items.length > 0)}
		onblur={close}
		onkeydown={onKeydown}
		placeholder={t('search.placeholder')}
		autocomplete="off"
		autocapitalize="off"
		spellcheck="false"
		maxlength="200"
		role="combobox"
		aria-expanded={expanded}
		aria-controls="saran"
		aria-autocomplete="list"
		aria-activedescendant={active >= 0 ? `saran-${active}` : undefined}
	/>
	{#if text}
		<button
			type="button"
			class="icon-btn absolute top-0.5 right-0.5"
			aria-label={t('search.clear')}
			onmousedown={(event) => event.preventDefault()}
			onclick={() => {
				text = '';
				found = { queries: [], items: [] };
				onSearch('');
				input?.focus();
			}}
		>
			<Icon name="close" size={18} />
		</button>
	{/if}
	{#if expanded}
		<!-- mousedown dicegah supaya fokus tidak berpindah sebelum klik sampai. -->
		<ul
			id="saran"
			role="listbox"
			aria-label={t('search.suggestions')}
			class="absolute inset-x-0 top-full z-20 mt-1 max-h-[60dvh] overflow-y-auto border border-line-strong bg-surface-2 py-1"
			onmousedown={(event) => event.preventDefault()}
		>
			{#each options as option, i (i)}
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<li
					id="saran-{i}"
					role="option"
					aria-selected={active === i}
					class="flex min-h-11 cursor-pointer items-center gap-3 px-3 py-1 hover:bg-surface-3 {active === i ? 'bg-surface-3' : ''}"
					onclick={() => choose(option)}
				>
					{#if option.kind === 'query'}
						<Icon name={option.past ? 'history' : 'search'} size={18} class="flex-none text-dim" />
						<span class="truncate">{option.query}</span>
					{:else}
						{@const { item } = option}
						<Artwork
							src={item.image}
							seed={item.type === 'artist' ? item.name : item.title}
							size={40}
							corner={item.type === 'artist' ? 0 : 4}
							class="w-10 flex-none {item.type === 'artist' ? 'rounded-full' : ''}"
						/>
						<span class="min-w-0">
							<span class="block truncate font-medium">{item.type === 'artist' ? item.name : item.title}</span>
							<span class="block truncate text-sm text-dim">{describe(item)}</span>
						</span>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
</form>
