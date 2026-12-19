<script lang="ts">
	import { resolve } from '$app/paths';
	import { ApiError, type ArtistProfile, type Release, type ReleaseTrack } from '#lib/api/client.ts';
	import { artistApi } from '#lib/api/endpoints.ts';
	import Artwork from '#lib/components/Artwork.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Icon, { type IconName } from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import State from '#lib/components/State.svelte';
	import { formatDateTime, formatDuration } from '#lib/format.ts';
	import { errorText, hasMessage, t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';

	const profile = new Resource<ArtistProfile>();
	const releases = new Resource<Release[]>();
	let name = $state('');
	let bio = $state('');
	let formError = $state<string | null>(null);
	let busy = $state(false);
	let deleting = $state<Release | null>(null);
	let deleteOpen = $state(false);

	$effect(() => {
		if (!auth.isArtist) return;
		void profile.load(() => artistApi.profile());
		void releases.load(() => artistApi.releases());
	});

	// Selama ada lagu yang diproses worker, status diperbarui otomatis setiap 4 detik.
	const pending = $derived(releases.data?.some((r) => r.coverPending || r.tracks.some((track) => track.status === 'processing')) ?? false);
	$effect(() => {
		if (!pending) return;
		const id = setInterval(async () => (releases.data = await artistApi.releases().catch(() => releases.data)), 4000);
		return () => clearInterval(id);
	});

	async function createProfile(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		formError = null;
		try {
			await artistApi.createProfile({ name, bio });
			await auth.reloadUser();
		} catch (err) {
			formError = errorText(err instanceof ApiError ? err.code : null);
		} finally {
			busy = false;
		}
	}

	async function removeRelease() {
		if (!deleting) return;
		const release = deleting;
		try {
			await artistApi.deleteRelease(release.id);
			releases.data = releases.data?.filter((r) => r.id !== release.id) ?? null;
			toasts.show(t('studio.deletedRelease'));
			deleteOpen = false;
		} catch (err) {
			toasts.error(errorText(err instanceof ApiError ? err.code : null));
		}
	}

	const statusIcon: Record<string, IconName> = { live: 'check', processing: 'refresh', failed: 'alert', blocked: 'alert', draft: 'note' };

	/** Sudah terlihat pendengar: jadwalnya lewat dan ada lagu yang tayang. */
	function isPublic(release: Release): boolean {
		return new Date(release.releaseAt) <= new Date() && release.tracks.some((track) => track.status === 'live');
	}

	function failure(track: ReleaseTrack): string | null {
		if (!track.failureReason) return null;
		const key = `studio.failure_${track.failureReason.split(':')[0]}`;
		return t((hasMessage(key) ? key : 'studio.failure_processing_error') as MessageKey);
	}
</script>

<svelte:head><title>{t('studio.title')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-5xl px-5 pt-8 pb-12 sm:px-8">
	{#if !auth.isArtist}
		<h1 class="font-display text-3xl font-semibold">{t('studio.createProfile')}</h1>
		<p class="mt-2 max-w-prose text-dim">{t('studio.createHint')}</p>
		<form class="mt-8 max-w-md space-y-4" onsubmit={createProfile}>
			<div>
				<label for="artist-name" class="label">{t('studio.artistName')}</label>
				<input id="artist-name" class="field" bind:value={name} maxlength="100" required />
			</div>
			<div>
				<label for="artist-bio" class="label">{t('studio.bio')}</label>
				<textarea id="artist-bio" class="field min-h-32" bind:value={bio} maxlength="2000"></textarea>
			</div>
			{#if formError}<p class="error-text" role="alert">{formError}</p>{/if}
			<button type="submit" class="btn btn-primary" disabled={busy || !name.trim()}>{t('studio.createAction')}</button>
		</form>
	{:else}
		<div class="flex flex-wrap items-end justify-between gap-4">
			<div>
				<h1 class="font-display text-3xl font-semibold">{profile.data?.name ?? t('studio.title')}</h1>
				{#if auth.user?.artistId}
					<a
						href={resolve('/(app)/artis/[id]', { id: auth.user.artistId })}
						class="text-sm text-dim underline-offset-4 hover:text-text hover:underline"
					>
						{t('track.goToArtist')}
					</a>
				{/if}
			</div>
			<div class="flex flex-wrap gap-2">
				<a href={resolve('/(app)/studio/statistik')} class="btn"><Icon name="chart" size={18} />{t('studio.stats')}</a>
				<a href={resolve('/(app)/studio/rilis-baru')} class="btn btn-primary"><Icon name="upload" size={18} />{t('studio.newRelease')}</a>
			</div>
		</div>

		<h2 class="section-title mt-10 mb-3">{t('studio.releases')}</h2>
		{#if releases.error}
			<State kind="error" message={releases.error} onRetry={releases.retry} />
		{:else if !releases.data}
			<State kind="loading" />
		{:else if !releases.data.length}
			<State kind="empty" icon="upload" message={t('studio.noReleases')} />
		{:else}
			<ul class="divide-y divide-line border-y border-line">
				{#each releases.data as release (release.id)}
					{@const scheduled = new Date(release.releaseAt).getTime() > Date.now()}
					<li class="grid gap-4 py-5 sm:grid-cols-[6rem_1fr_auto]">
						<Artwork src={release.coverUrl} seed={release.title} corner={10} class="w-24" />
						<div class="min-w-0">
							<h3 class="truncate text-lg font-semibold">{release.title}</h3>
							<p class="text-sm text-dim">
								{t(`common.${release.albumType}` as MessageKey)} ·
								{scheduled
									? t('studio.scheduled', { date: formatDateTime(release.releaseAt) })
									: t('studio.releasedOn', { date: formatDateTime(release.releaseAt) })}
								{#if release.coverPending}<span>· {t('studio.coverPending')}</span>{/if}
							</p>
							<ol class="mt-3 space-y-1.5">
								{#each release.tracks as track (track.id)}
									<li class="flex flex-wrap items-center gap-x-3 text-sm">
										<span class="tabular w-5 text-right text-dim">{track.trackNumber}</span>
										<span class="min-w-0 truncate">{track.title}</span>
										<span
											class="flex items-center gap-1.5 {track.status === 'live'
												? 'text-success'
												: track.status === 'failed' || track.status === 'blocked'
													? 'text-danger'
													: 'text-dim'}"
										>
											<Icon name={statusIcon[track.status] ?? 'note'} size={14} />{t(`studio.status_${track.status}` as MessageKey)}
										</span>
										{#if track.durationMs}<span class="tabular font-display text-dim">{formatDuration(track.durationMs)}</span>{/if}
										{#if failure(track)}<span class="w-full pl-8 text-danger">{failure(track)}</span>{/if}
									</li>
								{/each}
							</ol>
						</div>
						<Menu
							label={t('track.actionsFor', { title: release.title })}
							items={() => [
								...(isPublic(release)
									? [
											{ label: t('track.goToAlbum'), icon: 'disc' as const, href: resolve('/(app)/album/[id]', { id: release.id }) },
											'separator' as const
										]
									: []),
								{
									label: t('studio.deleteRelease'),
									icon: 'trash',
									danger: true,
									onSelect: () => {
										deleting = release;
										deleteOpen = true;
									}
								}
							]}
						/>
					</li>
				{/each}
			</ul>
		{/if}
	{/if}
</div>

<Dialog bind:open={deleteOpen} title={t('studio.deleteRelease')}>
	<p>{t('studio.deleteReleaseBody', { title: deleting?.title ?? '' })}</p>
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" onclick={() => (deleteOpen = false)}>{t('common.cancel')}</button>
		<button type="button" class="btn btn-danger" onclick={removeRelease}>{t('studio.deleteRelease')}</button>
	{/snippet}
</Dialog>
