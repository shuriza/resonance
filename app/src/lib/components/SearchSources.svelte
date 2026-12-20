<script lang="ts">
	import { resolve } from '$app/paths';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { audiusHref } from '#lib/tracks.ts';

	let { source, query = '' }: { source: 'youtube' | 'audius'; query?: string } = $props();
	const youtube = $derived(`${resolve('/(app)/cari')}${query ? `?${new URLSearchParams({ q: query })}` : ''}`);
</script>

<nav aria-label={t('audius.source')} class="flex flex-wrap gap-2">
	<a
		href={youtube}
		class="btn min-h-9 px-3 text-sm"
		class:btn-primary={source === 'youtube'}
		aria-current={source === 'youtube' ? 'page' : undefined}
	>
		YouTube Music
	</a>
	<a
		href={audiusHref(query ? { q: query } : undefined)}
		class="btn min-h-9 px-3 text-sm"
		class:btn-primary={source === 'audius'}
		aria-current={source === 'audius' ? 'page' : undefined}
	>
		Audius
	</a>
</nav>
