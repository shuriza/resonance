<script lang="ts">
	import { formatDate, formatNumber } from '#lib/format.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	// Satu seri, satu sumbu: jumlah putar per hari. Batang memakai warna aksen, teks sumbu memakai
	// warna teks. Nilai dibaca lewat tooltip (mouse/sentuh) atau tabel di bawahnya (keyboard).
	let { data }: { data: { date: string; plays: number }[] } = $props();

	const height = 220;
	const margin = { top: 10, right: 4, bottom: 24, left: 36 };
	let width = $state(720);
	let active = $state<number | null>(null);

	const max = $derived(nice(Math.max(1, ...data.map((d) => d.plays))));
	const ticks = $derived(max <= 2 ? [0, max] : [0, max / 2, max]);
	const innerW = $derived(Math.max(1, width - margin.left - margin.right));
	const innerH = height - margin.top - margin.bottom;
	const band = $derived(innerW / data.length);
	const bar = $derived(Math.max(1, Math.min(24, band - 2)));

	function nice(value: number): number {
		const step = 10 ** Math.floor(Math.log10(value));
		for (const m of [1, 2, 4, 5, 10]) if (value <= m * step) return Math.max(2, m * step);
		return value;
	}

	const y = (plays: number) => margin.top + innerH - (plays / max) * innerH;
	const x = (i: number) => margin.left + i * band + (band - bar) / 2;

	/** Batang dengan ujung atas membulat 4 px dan pangkal rata di garis dasar. */
	function shape(i: number, plays: number): string {
		const top = y(plays);
		const base = margin.top + innerH;
		const r = Math.min(4, bar / 2, base - top);
		const left = x(i);
		return `M${left},${base}V${top + r}Q${left},${top} ${left + r},${top}H${left + bar - r}Q${left + bar},${top} ${left + bar},${top + r}V${base}Z`;
	}

	const labels = $derived([...new Set([0, Math.floor((data.length - 1) / 2), data.length - 1])]);
	const tip = $derived(active === null ? null : { day: data[active], left: Math.min(width - 130, Math.max(0, x(active) + bar / 2 - 65)) });
	const dayLabel = (date: string) => formatDate(`${date}T00:00:00`);
</script>

<div class="relative" bind:clientWidth={width}>
	<svg {width} {height} role="img" aria-label={t('stats.chartLabel')} onpointerleave={() => (active = null)}>
		{#each ticks as tick (tick)}
			<line x1={margin.left} x2={width - margin.right} y1={y(tick)} y2={y(tick)} stroke="var(--line)" />
			<text x={margin.left - 8} y={y(tick) + 4} text-anchor="end" font-size="12" fill="var(--dim)" class="tabular">
				{formatNumber(tick)}
			</text>
		{/each}
		{#each data as d, i (d.date)}
			{#if d.plays > 0}<path d={shape(i, d.plays)} fill="var(--accent)" opacity={active === null || active === i ? 1 : 0.45} />{/if}
			<!-- Area tunjuk selebar satu hari dan setinggi grafik, lebih besar dari batangnya. -->
			<rect
				x={margin.left + i * band}
				y={margin.top}
				width={band}
				height={innerH}
				fill="transparent"
				role="presentation"
				onpointerenter={() => (active = i)}
				onpointerdown={() => (active = i)}
			/>
		{/each}
		{#each labels as i (i)}
			<text
				x={i === 0 ? margin.left : i === data.length - 1 ? width - margin.right : x(i) + bar / 2}
				y={height - 6}
				text-anchor={i === 0 ? 'start' : i === data.length - 1 ? 'end' : 'middle'}
				font-size="12"
				fill="var(--dim)"
			>
				{dayLabel(data[i].date)}
			</text>
		{/each}
	</svg>
	{#if tip}
		<div
			class="pointer-events-none absolute top-0 w-[130px] border border-line-strong bg-surface-2 px-3 py-2 text-sm"
			style="left: {tip.left}px"
		>
			<p class="text-dim">{dayLabel(tip.day.date)}</p>
			<p class="font-semibold">{t('stats.playsCount', { n: formatNumber(tip.day.plays) })}</p>
		</div>
	{/if}
</div>
<details class="mt-3">
	<summary class="inline-flex min-h-11 items-center text-sm text-dim underline-offset-4 hover:text-text hover:underline">
		{t('stats.asTable')}
	</summary>
	<div class="mt-2 max-h-72 overflow-y-auto border border-line">
		<table class="w-full text-sm">
			<thead class="sticky top-0 bg-surface">
				<tr>
					<th scope="col" class="px-3 py-2 text-left font-semibold">{t('stats.date')}</th>
					<th scope="col" class="px-3 py-2 text-right font-semibold">{t('stats.plays')}</th>
				</tr>
			</thead>
			<tbody>
				{#each [...data].reverse() as d (d.date)}
					<tr class="border-t border-line">
						<td class="px-3 py-1.5">{dayLabel(d.date)}</td>
						<td class="tabular px-3 py-1.5 text-right">{formatNumber(d.plays)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
</details>
