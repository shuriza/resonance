<script lang="ts">
	import Segmented from '../Segmented.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings, type PlayerMode } from '#lib/stores/settings.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	const modes = $derived<{ value: PlayerMode; label: string }[]>([
		{ value: 'video', label: t('common.video') },
		{ value: 'cover', label: t('settings.coverMode') },
		{ value: 'audius', label: t('settings.audioOnly') }
	]);

	let selection = 0;

	async function select(mode: PlayerMode) {
		const request = ++selection;
		if (mode !== 'video' || player.track?.source.kind !== 'youtube') {
			settings.setPlayerMode(mode);
			return;
		}

		// Di ponsel, buka tempat videonya sebelum mengganti mode agar lagu aktif tidak dijeda.
		if (ui.videoInNowPlayingOnly && !ui.nowPlayingOpen) {
			await ui.openNowPlaying()?.catch(() => undefined);
			if (request !== selection) return;
		}
		settings.setPlayerMode(mode);
		ui.optionsOpen = false;
		if (!ui.videoInNowPlayingOnly && !ui.nowPlayingOpen && !ui.panelOpen) ui.setPanel(true);
	}
</script>

<Segmented label={t('settings.playerMode')} options={modes} value={settings.playerMode} onSelect={select} />
{#if settings.playerMode === 'cover'}
	<p class="hint">{t('settings.coverModeHint')}</p>
{:else if settings.audioOnly}
	<p class="hint">{t('settings.audioOnlyHint')}</p>
{:else if ui.videoInNowPlayingOnly}
	<p class="hint">{t('settings.mobileVideoHint')}</p>
{/if}
