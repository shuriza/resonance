<script lang="ts">
	import { resolve } from '$app/paths';
	import type { ArtistStats } from '#lib/api/client.ts';
	import { artistApi } from '#lib/api/endpoints.ts';
	import Icon from '#lib/components/Icon.svelte';
	import PlaysChart from '#lib/components/PlaysChart.svelte';
	import State from '#lib/components/State.svelte';
	import { formatNumber } from '#lib/format.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';

	const stats = new Resource<ArtistStats>();
	let days = $state(28);

	$effect(() => {
		const range = days;
		void stats.load(() => artistApi.stats(range));
	});

	const locale = $derived(i18n.locale === 'id' ? 'id-ID' : 'en-GB');
	const regions = $derived(new Intl.DisplayNames([locale], { type: 'region' }));
	const maxTrack = $derived(Math.max(1, ...(stats.data?.topTracks.map((x) => x.plays) ?? [])));
</script>

<svelte:head><title>{t('stats.title')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-5xl px-5 pt-8 pb-12 sm:px-8">
	<a href={resolve('/(app)/studio')} class="btn btn-quiet -ml-4 text-dim"><Icon name="chevronLeft" size={18} />{t('studio.title')}</a>
	<div class="mt-2 flex flex-wrap items-center justify-between gap-4">
		<h1 class="font-display text-3xl font-semibold">{t('stats.title')}</h1>
		<fieldset>
			<legend class="sr-only">{t('stats.range')}</legend>
			<div class="flex border border-line-strong">
				{#each [7, 28, 90] as value (value)}
					<label
						class="flex min-h-11 cursor-pointer items-center px-4 text-sm hover:bg-surface-2 has-checked:bg-surface-3 has-checked:font-semibold has-focus-visible:outline-2 has-focus-visible:outline-accent"
					>
						<input type="radio" name="range" {value} bind:group={days} class="sr-only" />
						{#if days === value}<span class="diamond mr-2" aria-hidden="true"></span>{/if}{t('stats.days', { n: value })}
					</label>
				{/each}
			</div>
		</fieldset>
	</div>

	{#if stats.error}
		<State kind="error" message={stats.error} onRetry={stats.retry} />
	{:else if !stats.data}
		<State kind="loading" />
	{:else}
		{@const data = stats.data}
		<dl class="mt-8 flex flex-wrap items-end gap-x-12 gap-y-6">
			<div>
				<dt class="text-sm text-dim">{t('stats.plays')}</dt>
				<dd class="font-display text-5xl font-bold">{formatNumber(data.totalPlays)}</dd>
			</div>
			<div>
				<dt class="text-sm text-dim">{t('stats.listeners')}</dt>
				<dd class="font-display text-3xl font-semibold">{formatNumber(data.uniqueListeners)}</dd>
			</div>
			<div>
				<dt class="text-sm text-dim">{t('stats.hours')}</dt>
				<dd class="font-display text-3xl font-semibold">
					{(data.totalPlayedMs / 3_600_000).toLocaleString(locale, { maximumFractionDigits: 1 })}
				</dd>
			</div>
		</dl>

		{#if data.totalPlays === 0}
			<State kind="empty" icon="chart" message={t('stats.empty')} />
		{:else}
			<section class="mt-10">
				<h2 class="section-title mb-4">{t('stats.chartTitle', { n: data.days })}</h2>
				<PlaysChart data={data.playsByDay} />
			</section>
			<div class="mt-12 grid gap-10 md:grid-cols-[1.4fr_1fr]">
				<section>
					<h2 class="section-title mb-3">{t('stats.topTracks')}</h2>
					<ol class="space-y-3">
						{#each data.topTracks as track, i (track.trackId)}
							<li class="grid grid-cols-[1.5rem_1fr_auto] items-center gap-x-3">
								<span class="tabular text-right text-sm text-dim">{i + 1}</span>
								<span class="min-w-0">
									<span class="block truncate">{track.title}</span>
									<span class="mt-1 block h-1 bg-surface-2" aria-hidden="true">
										<span class="block h-full bg-line-strong" style="width: {(track.plays / maxTrack) * 100}%"></span>
									</span>
								</span>
								<span class="tabular font-display text-sm text-dim">{t('stats.playsCount', { n: formatNumber(track.plays) })}</span>
							</li>
						{/each}
					</ol>
				</section>
				{#if data.countries.length}
					<section>
						<h2 class="section-title mb-3">{t('stats.countries')}</h2>
						<ul class="divide-y divide-line border-y border-line">
							{#each data.countries as row (row.country)}
								<li class="flex min-h-11 items-center justify-between">
									<span>{regions.of(row.country) ?? row.country}</span>
									<span class="tabular font-display text-dim">{formatNumber(row.plays)}</span>
								</li>
							{/each}
						</ul>
						<p class="hint">{t('stats.countriesHint')}</p>
					</section>
				{/if}
			</div>
		{/if}
	{/if}
</div>
