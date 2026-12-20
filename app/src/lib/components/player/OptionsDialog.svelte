<script lang="ts">
	import Dialog from '../Dialog.svelte';
	import Icon from '../Icon.svelte';
	import Segmented from '../Segmented.svelte';
	import Switch from '../Switch.svelte';
	import PlayerMode from './PlayerMode.svelte';
	import { playPage, share } from '#lib/commands.ts';
	import { i18n, t } from '#lib/i18n/index.svelte.ts';
	import { miniWindow } from '#lib/pip.svelte.ts';
	import { isTauri } from '#lib/platform.ts';
	import { RATES } from '#lib/player/youtube.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { sleep } from '#lib/stores/sleep.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';
	import { audiusHref, shareTarget, videoIdOf } from '#lib/tracks.ts';

	const track = $derived(player.track);
	const videoId = $derived(videoIdOf(track));
	const shareable = $derived(track && shareTarget(track));
	const rates = $derived(RATES.map((value) => ({ value, label: `${value.toLocaleString(i18n.locale === 'id' ? 'id-ID' : 'en-GB')}×` })));
	/** Nama kualitas dari YouTube, misalnya `hd1080` atau `large`. */
	const NAMES: Record<string, string> = {
		highres: '4320p',
		hd2880: '2880p',
		hd2160: '2160p',
		hd1440: '1440p',
		hd1080: '1080p',
		hd720: '720p',
		large: '480p',
		medium: '360p',
		small: '240p',
		tiny: '144p'
	};
	const delivered = $derived(NAMES[player.videoQuality ?? '']);
	const minutes = [5, 15, 30, 45, 60];

	function choose(action: () => void) {
		ui.optionsOpen = false;
		action();
	}
</script>

<Dialog bind:open={ui.optionsOpen} title={t('player.options')}>
	<div class="space-y-5">
		<Segmented label={t('options.speed')} options={rates} value={player.snapshot.rate} onSelect={(rate) => player.setRate(rate)} />
		{#if !isTauri}
			<PlayerMode />
		{/if}
		{#if !ui.videoInNowPlayingOnly && (isTauri || settings.playerMode === 'video')}
			<Switch
				checked={settings.musicFocus}
				label={t('settings.musicFocus')}
				hint={t('settings.musicFocusHint')}
				onChange={(on) => settings.setMusicFocus(on)}
			/>
		{/if}

		{#if player.usesYouTube}
			<div>
				<p class="label">{t('options.videoQuality')}</p>
				<p class="hint">
					{#if delivered}{t('options.videoNow', { quality: delivered })}{/if}
					{t('options.audioNote')}
				</p>
			</div>
		{/if}

		<fieldset>
			<legend class="label">{t('sleep.title')}</legend>
			<div class="flex flex-wrap gap-2">
				{#each minutes as n (n)}
					<button type="button" class="btn px-3 text-sm" onclick={() => choose(() => sleep.startMinutes(n))}>
						{t('common.minutes', { n })}
					</button>
				{/each}
				<button type="button" class="btn px-3 text-sm" disabled={!track} onclick={() => choose(() => sleep.startEndOfTrack())}>
					{t('sleep.endOfTrack')}
				</button>
				{#if sleep.active}
					<button type="button" class="btn btn-quiet px-3 text-sm" onclick={() => sleep.cancel()}>{t('sleep.cancel')}</button>
				{/if}
			</div>
			{#if sleep.active}
				<p class="hint" role="status">
					{sleep.afterTrack ? t('sleep.activeTrack') : t('sleep.activeMinutes', { n: Math.max(1, Math.ceil(sleep.remainingMs / 60_000)) })}
				</p>
			{/if}
		</fieldset>

		<div class="border-t border-line pt-2">
			<Switch
				checked={settings.skipSegments}
				label={t('settings.skipSegments')}
				hint={t('settings.skipSegmentsHint')}
				onChange={(on) => settings.setSkipSegments(on)}
			/>
			<Switch
				checked={settings.autoplay}
				label={t('settings.autoplay')}
				hint={t('settings.autoplayHint')}
				onChange={(on) => settings.setAutoplay(on)}
			/>
		</div>

		<div class="flex flex-wrap gap-2 border-t border-line pt-4">
			{#if ui.floatingPlayerAllowed}
				<button
					type="button"
					class="btn"
					aria-pressed={ui.floating}
					disabled={!track}
					onclick={() => choose(() => (ui.floating = !ui.floating))}
				>
					<Icon name="float" size={18} />{t(ui.floating ? 'options.closeFloating' : 'options.floating')}
				</button>
			{/if}
			{#if miniWindow.supported && !ui.videoInNowPlayingOnly}
				<button
					type="button"
					class="btn"
					aria-pressed={miniWindow.open}
					disabled={!track}
					onclick={() => choose(() => void miniWindow.toggle())}
				>
					<Icon name="pip" size={18} />{t('options.pip')}
				</button>
			{/if}
			{#if videoId}
				<button type="button" class="btn" onclick={() => choose(() => playPage('radio', videoId))}>
					<Icon name="radio" size={18} />{t('track.startRadio')}
				</button>
			{/if}
			{#if track && shareable}
				<button type="button" class="btn" onclick={() => choose(() => void share(track.title, shareable))}>
					<Icon name="share" size={18} />{t('common.share')}
				</button>
			{/if}
			{#if videoId}
				{#if !isTauri}
					<a class="btn" href={audiusHref({ video: videoId })} onclick={() => (ui.optionsOpen = false)}>
						<Icon name="note" size={18} />{t('audius.findVersion')}
					</a>
				{/if}
				<a class="btn" href="https://music.youtube.com/watch?v={videoId}" target="_blank" rel="noreferrer">
					<Icon name="external" size={18} />{t('options.openYouTube')}
				</a>
			{/if}
		</div>
	</div>
</Dialog>
