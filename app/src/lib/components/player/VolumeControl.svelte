<script lang="ts">
	import Icon from '../Icon.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { toggleMute } from '#lib/shortcuts.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	let { class: className = '' }: { class?: string } = $props();

	const volume = $derived(player.snapshot.volume);
</script>

<div class="flex items-center {className}">
	<button type="button" class="icon-btn" aria-label={volume > 0 ? t('player.mute') : t('player.unmute')} onclick={toggleMute}>
		<Icon name={volume === 0 ? 'mute' : volume < 0.5 ? 'volumeLow' : 'volume'} size={18} />
	</button>
	<input
		type="range"
		class="range w-24"
		min="0"
		max="1"
		step="0.01"
		value={volume}
		style="--fill: {volume * 100}%"
		aria-label={t('player.volume')}
		aria-valuetext="{Math.round(volume * 100)}%"
		oninput={(e) => player.setVolume(Number(e.currentTarget.value))}
	/>
</div>
