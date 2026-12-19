<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { t } from '#lib/i18n/index.svelte.ts';

	const missing = $derived(page.status === 404);
</script>

<svelte:head><title>{missing ? t('errors.pageMissing') : t('errors.pageBroken')} · {t('app.name')}</title></svelte:head>

<main class="grid min-h-dvh content-center justify-items-start gap-4 px-6 sm:px-12">
	<h1 class="font-display text-3xl font-semibold">{missing ? t('errors.pageMissing') : t('errors.pageBroken')}</h1>
	<p class="max-w-prose text-dim">{missing ? t('errors.pageMissingHint') : t('errors.pageBrokenHint')}</p>
	<div class="mt-2 flex flex-wrap gap-3">
		<a href={resolve('/(app)')} class="btn btn-primary">{t('errors.goHome')}</a>
		{#if !missing}<button type="button" class="btn" onclick={() => location.reload()}>{t('errors.reload')}</button>{/if}
	</div>
</main>
