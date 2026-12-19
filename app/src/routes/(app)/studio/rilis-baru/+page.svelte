<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { ApiError, uploadFile } from '#lib/api/client.ts';
	import { artistApi } from '#lib/api/endpoints.ts';
	import Icon from '#lib/components/Icon.svelte';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';

	interface TrackInput {
		key: number;
		title: string;
		file: File | null;
		explicit: boolean;
		isrc: string;
	}

	// Jenis konten diambil dari ekstensi: File.type sering kosong atau berbeda antarbrowser.
	const AUDIO: Record<string, string> = {
		mp3: 'audio/mpeg',
		flac: 'audio/flac',
		wav: 'audio/wav',
		m4a: 'audio/mp4',
		aac: 'audio/aac',
		ogg: 'audio/ogg',
		oga: 'audio/ogg',
		opus: 'audio/opus'
	};
	const IMAGE: Record<string, string> = { jpg: 'image/jpeg', jpeg: 'image/jpeg', png: 'image/png', webp: 'image/webp' };

	let nextKey = 1;
	const blank = (): TrackInput => ({ key: nextKey++, title: '', file: null, explicit: false, isrc: '' });

	let title = $state('');
	let albumType = $state<'single' | 'ep' | 'album'>('single');
	let releaseAt = $state('');
	let cover = $state.raw<File | null>(null);
	let coverPreview = $state<string | null>(null);
	let tracks = $state<TrackInput[]>([blank()]);
	let rights = $state(false);
	let error = $state<string | null>(null);
	let progress = $state<string | null>(null);

	const extension = (file: File) => file.name.split('.').pop()?.toLowerCase() ?? '';

	function pickAudio(track: TrackInput, file: File | null) {
		track.file = file;
		if (file && !track.title.trim()) {
			track.title = file.name
				.replace(/\.[^.]+$/, '')
				.replace(/^\d{1,3}[\s._-]+/, '')
				.replace(/_/g, ' ')
				.trim();
		}
	}

	$effect(() => {
		if (!cover) {
			coverPreview = null;
			return;
		}
		const url = URL.createObjectURL(cover);
		coverPreview = url;
		return () => URL.revokeObjectURL(url);
	});

	async function upload(kind: 'audio' | 'artwork', file: File, label: string): Promise<string> {
		const contentType = (kind === 'audio' ? AUDIO : IMAGE)[extension(file)];
		if (!contentType) throw new ApiError(400, 'unsupported_type', file.name);
		const ticket = await artistApi.createUpload({ kind, contentType, fileName: file.name, sizeBytes: file.size });
		progress = t('release.uploading', { name: label, percent: 0 });
		await uploadFile(ticket, file, (fraction) => (progress = t('release.uploading', { name: label, percent: Math.round(fraction * 100) })));
		return ticket.uploadId;
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		const missing = tracks.findIndex((track) => !track.file);
		if (missing >= 0) {
			error = t('release.missingAudio', { n: missing + 1 });
			return;
		}
		progress = t('common.loading');
		try {
			const coverUploadId = cover ? await upload('artwork', cover, t('release.cover')) : undefined;
			const inputs = [];
			for (const track of tracks) {
				inputs.push({
					title: track.title.trim(),
					audioUploadId: await upload('audio', track.file!, track.title),
					explicit: track.explicit,
					isrc: track.isrc.trim() || undefined
				});
			}
			progress = t('release.creating');
			await artistApi.createRelease({
				title: title.trim(),
				albumType,
				releaseAt: releaseAt ? new Date(releaseAt).toISOString() : undefined,
				coverUploadId,
				tracks: inputs,
				rightsConfirmed: rights
			});
			toasts.show(t('release.created'));
			void goto(resolve('/(app)/studio'));
		} catch (err) {
			error = errorText(err instanceof ApiError ? err.code : null);
		} finally {
			progress = null;
		}
	}
</script>

<svelte:head><title>{t('release.title')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-3xl px-5 pt-8 pb-16 sm:px-8">
	<a href={resolve('/(app)/studio')} class="btn btn-quiet -ml-4 text-dim"><Icon name="chevronLeft" size={18} />{t('studio.title')}</a>
	<h1 class="mt-2 font-display text-3xl font-semibold">{t('release.title')}</h1>

	<form class="mt-8 space-y-8" onsubmit={submit}>
		<div class="grid gap-6 sm:grid-cols-[12rem_1fr]">
			<div class="file-field">
				<span class="label" id="cover-label">{t('release.cover')}</span>
				<input
					id="cover"
					type="file"
					accept=".jpg,.jpeg,.png,.webp"
					class="sr-only"
					onchange={(e) => (cover = e.currentTarget.files?.[0] ?? null)}
					aria-labelledby="cover-label"
					aria-describedby="cover-hint"
				/>
				<label for="cover" class="block w-48">
					<span class="chamfer grid aspect-square place-items-center bg-surface-2 text-dim hover:bg-surface-3" style="--c: 16px">
						{#if coverPreview}
							<img src={coverPreview} alt="" width="192" height="192" class="h-full w-full object-cover" />
						{:else}
							<span class="flex flex-col items-center gap-2 text-sm"><Icon name="image" size={28} />{t('release.chooseFile')}</span>
						{/if}
					</span>
				</label>
				<p id="cover-hint" class="hint">{t('release.coverHint')}</p>
			</div>
			<div class="space-y-4">
				<div>
					<label for="r-title" class="label">{t('release.releaseTitle')}</label>
					<input id="r-title" class="field" bind:value={title} maxlength="200" required />
				</div>
				<div>
					<label for="r-type" class="label">{t('release.type')}</label>
					<select id="r-type" class="field" bind:value={albumType}>
						<option value="single">{t('common.single')}</option>
						<option value="ep">{t('common.ep')}</option>
						<option value="album">{t('common.album')}</option>
					</select>
				</div>
				<div>
					<label for="r-date" class="label">{t('release.date')}</label>
					<input id="r-date" type="datetime-local" class="field" bind:value={releaseAt} aria-describedby="date-hint" />
					<p id="date-hint" class="hint">{t('release.dateHint')}</p>
				</div>
			</div>
		</div>

		<fieldset>
			<legend class="section-title mb-3">{t('release.tracks')}</legend>
			<ol class="divide-y divide-line border-y border-line">
				{#each tracks as track, i (track.key)}
					<li class="grid gap-4 py-5 sm:grid-cols-2">
						<div class="flex items-center justify-between sm:col-span-2">
							<p class="font-display font-semibold">{t('release.trackN', { n: i + 1 })}</p>
							{#if tracks.length > 1}
								<button
									type="button"
									class="icon-btn"
									aria-label={t('release.removeTrack', { n: i + 1 })}
									onclick={() => (tracks = tracks.filter((x) => x.key !== track.key))}
								>
									<Icon name="close" size={16} />
								</button>
							{/if}
						</div>
						<div class="file-field">
							<span class="label" id="audio-label-{track.key}">{t('release.audioFile')}</span>
							<input
								id="audio-{track.key}"
								type="file"
								accept=".mp3,.flac,.wav,.m4a,.aac,.ogg,.oga,.opus,audio/*"
								class="sr-only"
								onchange={(e) => pickAudio(track, e.currentTarget.files?.[0] ?? null)}
								aria-labelledby="audio-label-{track.key}"
								aria-describedby="audio-hint"
							/>
							<label for="audio-{track.key}" class="btn w-full justify-start">
								<Icon name="note" size={18} class="flex-none" /><span class="truncate">{track.file?.name ?? t('release.chooseFile')}</span>
							</label>
						</div>
						<div>
							<label for="title-{track.key}" class="label">{t('release.trackTitle')}</label>
							<input id="title-{track.key}" class="field" bind:value={track.title} maxlength="200" required />
						</div>
						<div>
							<label for="isrc-{track.key}" class="label">{t('release.isrc')}</label>
							<input id="isrc-{track.key}" class="field" bind:value={track.isrc} maxlength="15" placeholder="IDA012400001" />
						</div>
						<label class="flex min-h-11 items-center gap-3 self-end">
							<input type="checkbox" bind:checked={track.explicit} class="h-4 w-4 accent-[var(--accent)]" />{t('release.explicit')}
						</label>
					</li>
				{/each}
			</ol>
			<p id="audio-hint" class="hint">{t('release.audioHint')}</p>
			<button type="button" class="btn mt-4" disabled={tracks.length >= 50} onclick={() => (tracks = [...tracks, blank()])}>
				<Icon name="plus" size={18} />{t('release.addTrack')}
			</button>
		</fieldset>

		<label class="flex items-start gap-3">
			<input type="checkbox" bind:checked={rights} required class="mt-1 h-4 w-4 flex-none accent-[var(--accent)]" />
			<span>{t('release.rights')}</span>
		</label>

		{#if error}<p class="error-text text-base" role="alert">{error}</p>{/if}
		<div class="flex flex-wrap items-center gap-4">
			<button type="submit" class="btn btn-primary" disabled={!!progress || !rights}>{t('release.submit')}</button>
			{#if progress}<p class="tabular text-dim" role="status">{progress}</p>{/if}
		</div>
	</form>
</div>

<style>
	/* Input berkas asli disembunyikan, jadi cincin fokusnya dipindah ke label yang terlihat. */
	.file-field input:focus-visible + label {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
</style>
