<script lang="ts">
	import { fly } from 'svelte/transition';
	import { ms } from '#lib/motion.ts';
	import Artwork from '../Artwork.svelte';
	import Backdrop from '../Backdrop.svelte';
	import CharacterCredit from '../CharacterCredit.svelte';
	import Icon, { type IconName } from '../Icon.svelte';
	import Controls from './Controls.svelte';
	import LikeButton from './LikeButton.svelte';
	import PlayerTabs from './PlayerTabs.svelte';
	import Progress from './Progress.svelte';
	import TrackTitle from './TrackTitle.svelte';
	import { share } from '#lib/commands.ts';
	import { t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { characters, sceneFor } from '#lib/stores/characters.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { stage } from '#lib/stores/stage.svelte.ts';
	import { ui, type PlayerTab } from '#lib/stores/ui.svelte.ts';
	import { shareTarget } from '#lib/tracks.ts';

	let panel: HTMLElement | undefined = $state();
	/** Antrean, lirik, atau terkait sedang dibuka di layar ini. */
	let showTabs = $state(false);

	const track = $derived(player.track);
	const showsVideo = $derived(ui.showsYouTubeVideo);
	const videoVisibleOnOpen = $derived((settings.musicFocus || ui.videoInNowPlayingOnly) && showsVideo);
	const scene = $derived(sceneFor(characters.active, 'playing'));
	const shareable = $derived(track && shareTarget(track));
	const tabs: { id: PlayerTab; label: MessageKey; icon: IconName }[] = [
		{ id: 'queue', label: 'player.queue', icon: 'queue' },
		{ id: 'lyrics', label: 'player.lyrics', icon: 'lyrics' },
		{ id: 'related', label: 'player.related', icon: 'radio' }
	];

	$effect(() => {
		if (ui.nowPlayingOpen) panel?.focus();
	});

	function onKeydown(event: KeyboardEvent) {
		if (event.key !== 'Escape' || document.querySelector('[role="menu"], dialog[open]')) return;
		if (showTabs && matchMedia('(max-width: 767px)').matches) showTabs = false;
		else ui.closeNowPlaying();
	}
</script>

{#snippet picture()}
	{#if showsVideo}
		<div class="h-full w-full" {@attach stage.slot('full')}></div>
	{:else if track}
		<Artwork src={player.artworkUrl} seed={track.title} alt={track.album ?? track.title} size={480} corner={showTabs ? 6 : 28} eager />
	{/if}
{/snippet}

{#if ui.nowPlayingOpen && track}
	<div
		bind:this={panel}
		role="dialog"
		aria-modal="true"
		aria-label={t('player.nowPlaying')}
		tabindex="-1"
		class="fixed inset-0 isolate z-40 flex flex-col overflow-hidden bg-bg pt-[env(safe-area-inset-top)] pb-[env(safe-area-inset-bottom)] outline-none"
		transition:fly={{ y: 40, duration: videoVisibleOnOpen ? 0 : ms(180) }}
		onkeydown={onKeydown}
	>
		<Backdrop {scene} mode={showTabs ? 'redup' : 'utama'} />
		<div class="flex flex-none items-center gap-2 px-2 py-1 md:px-6 md:py-3">
			<button type="button" class="icon-btn bg-surface" aria-label={t('player.collapse')} onclick={() => ui.closeNowPlaying()}>
				<Icon name="chevronDown" size={24} />
			</button>
			<div class="min-w-0 flex-1 text-center">
				{#if player.queue.context}
					<p class="truncate text-sm text-dim">{t('player.from', { title: player.queue.context.title })}</p>
				{/if}
				<CharacterCredit {scene} />
			</div>
			<button
				type="button"
				class="icon-btn bg-surface"
				aria-label={t('player.options')}
				aria-haspopup="dialog"
				onclick={() => (ui.optionsOpen = true)}
			>
				<Icon name="more" />
			</button>
		</div>

		<!-- Ponsel dengan antrean atau lirik terbuka: pemutar mengecil menjadi satu baris di atasnya. Layar
		     lebar: pemutar di kiri, daftar di kanan. -->
		<div class="flex min-h-0 flex-1 {showTabs ? 'max-md:flex-col' : ''}">
			{#if showTabs}
				<div class="flex-none px-4 pb-3 md:hidden">
					{#if showsVideo}
						<div class="mx-auto mb-3 h-[200px] w-full max-w-96">{@render picture()}</div>
					{/if}
					<div class="flex items-center gap-3">
						{#if !showsVideo}
							<div class="h-16 w-16 flex-none">{@render picture()}</div>
						{/if}
						<div class="min-w-0 flex-1"><TrackTitle /></div>
						<button
							type="button"
							class="btn btn-primary h-11 w-11 p-0"
							aria-label={player.isPlaying || player.isBusy ? t('common.pause') : t('common.play')}
							onclick={() => player.toggle()}
						>
							<Icon name={player.isPlaying || player.isBusy ? 'pause' : 'play'} size={20} />
						</button>
					</div>
				</div>
			{/if}

			<div
				class="min-h-0 flex-1 flex-col justify-center-safe gap-5 overflow-y-auto px-6 pb-6 md:max-w-2xl md:px-[4vw] {showTabs
					? 'hidden md:flex'
					: 'flex'}"
			>
				<div
					class="mx-auto w-full flex-none md:mx-0 {showsVideo && track.video
						? 'aspect-video min-h-[200px] max-w-[min(100%,40rem)]'
						: 'aspect-square min-h-[200px] max-w-[min(100%,24rem,44dvh)] min-w-[200px]'}"
				>
					{@render picture()}
				</div>
				<div class="flex items-start gap-3">
					<div class="min-w-0 flex-1"><TrackTitle size="xl" level="h2" /></div>
					<LikeButton size={24} />
				</div>
				<Progress large />
				<Controls large />
				<div class="flex flex-wrap justify-center gap-2 md:justify-start">
					{#each tabs as tab (tab.id)}
						<button
							type="button"
							class="btn px-3"
							aria-pressed={showTabs && ui.tab === tab.id}
							onclick={() => {
								showTabs = !(showTabs && ui.tab === tab.id);
								ui.tab = tab.id;
							}}
						>
							<Icon name={tab.icon} size={18} />{t(tab.label)}
						</button>
					{/each}
					{#if shareable}
						<button type="button" class="btn w-11 px-0" aria-label={t('common.share')} onclick={() => void share(track.title, shareable)}>
							<Icon name="share" size={18} />
						</button>
					{/if}
				</div>
			</div>

			{#if showTabs}
				<div
					class="flex min-h-0 flex-1 flex-col border-line max-md:border-t md:my-6 md:mr-6 md:border {characters.active ? 'bg-surface' : ''}"
				>
					<PlayerTabs large />
				</div>
			{/if}
		</div>
	</div>
{/if}
