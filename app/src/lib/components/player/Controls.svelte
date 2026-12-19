<script lang="ts">
	import Icon from '../Icon.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	let { large = false }: { large?: boolean } = $props();

	const repeatLabel = $derived(
		player.snapshot.repeat === 'one'
			? t('player.repeatOne')
			: player.snapshot.repeat === 'all'
				? t('player.repeatAll')
				: t('player.repeatOff')
	);
	const hasTrack = $derived(!!player.current);
	const running = $derived(player.isPlaying || player.isBusy);
</script>

<div class="flex items-center justify-center {large ? 'gap-3 sm:gap-4' : 'gap-1'}">
	<button
		type="button"
		class="icon-btn toggle"
		aria-pressed={player.snapshot.shuffle}
		aria-label={player.snapshot.shuffle ? t('player.shuffleOn') : t('player.shuffleOff')}
		onclick={() => player.toggleShuffle()}
	>
		<Icon name="shuffle" size={large ? 22 : 18} />
	</button>
	<button type="button" class="icon-btn" aria-label={t('player.previous')} disabled={!hasTrack} onclick={() => player.previous()}>
		<Icon name="prev" size={large ? 24 : 20} />
	</button>
	<button
		type="button"
		class="btn btn-primary relative p-0 {large ? 'h-16 w-16' : 'h-11 w-11'}"
		aria-label={running ? t('common.pause') : t('common.play')}
		aria-busy={player.isBusy}
		disabled={!hasTrack}
		onclick={() => player.toggle()}
	>
		<Icon name={running ? 'pause' : 'play'} size={large ? 28 : 20} />
		{#if player.isBusy}<span class="memuat" aria-hidden="true"></span>{/if}
	</button>
	<button type="button" class="icon-btn" aria-label={t('player.next')} disabled={!hasTrack} onclick={() => player.next()}>
		<Icon name="next" size={large ? 24 : 20} />
	</button>
	<button
		type="button"
		class="icon-btn toggle"
		aria-pressed={player.snapshot.repeat !== 'off'}
		aria-label={repeatLabel}
		onclick={() => player.cycleRepeat()}
	>
		<Icon name={player.snapshot.repeat === 'one' ? 'repeatOne' : 'repeat'} size={large ? 22 : 18} />
	</button>
</div>

<style>
	/* Garis berjalan di kaki tombol putar selama lagu disiapkan. */
	.memuat {
		position: absolute;
		inset-inline: 10px;
		bottom: 4px;
		height: 2px;
		overflow: hidden;
	}
	.memuat::after {
		content: '';
		position: absolute;
		inset-block: 0;
		width: 45%;
		background: var(--on-accent);
		animation: jalan 0.9s ease-in-out infinite alternate;
	}
	@keyframes jalan {
		from {
			left: 0;
		}
		to {
			left: 55%;
		}
	}
</style>
