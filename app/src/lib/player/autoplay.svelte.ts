import { untrack } from 'svelte';
import { player } from '#lib/stores/player.svelte.ts';
import { settings } from '#lib/stores/settings.svelte.ts';
import { fromYouTube, videoIdOf } from '#lib/tracks.ts';
import { ytApi } from '#lib/yt/api.ts';

/** Antrean disambung saat sisa lagunya tinggal segini. */
const LOW = 3;
const FIRST_RETRY_MS = 5_000;
const MAX_RETRY_MS = 60_000;

/** Radio: sambung antrean dengan lagu yang mirip lagu terakhirnya, selama pengguna tidak mengulang
 * antrean. Dipanggil sekali dari layout utama. */
export function useAutoplay() {
	let seed: string | null = null;
	let seedAnchor: string | null = null;
	let next: string | null = null;
	let busy = false;
	let retryAt = 0;
	let retryDelay = FIRST_RETRY_MS;

	function scheduleRetry() {
		retryAt = performance.now() + retryDelay;
		retryDelay = Math.min(retryDelay * 2, MAX_RETRY_MS);
	}

	async function extend(from: string, anchor: string, fresh: boolean) {
		busy = true;
		if (fresh) [seed, seedAnchor, next] = [from, anchor, null];
		try {
			const page = await ytApi.radio(seed ?? from, next ?? undefined);
			if (!settings.autoplay || settings.audioOnly || !player.queue.items.some((item) => item.uid === anchor)) {
				seed = null;
				return;
			}
			if (await player.extendRadio(page.tracks.map(fromYouTube))) {
				retryAt = 0;
				retryDelay = FIRST_RETRY_MS;
			} else {
				scheduleRetry();
			}
			next = page.next && page.next !== next ? page.next : null;
			if (!next) seed = null;
		} catch {
			scheduleRetry();
		} finally {
			busy = false;
		}
	}

	$effect(() => {
		const { items, current, repeat } = player.queue;
		const active = player.isPlaying || player.isBusy;
		if (!settings.autoplay || settings.audioOnly || !active || repeat !== 'off' || current === undefined || busy) return;
		if (performance.now() < retryAt) return;
		if (items.length - 1 - current >= LOW) return;
		const last = items.findLast((item) => item.track.source.kind === 'youtube');
		const videoId = videoIdOf(last?.track);
		const hasRadio = items.some((item) => item.origin === 'radio');
		if (videoId && last) untrack(() => void extend(videoId, last.uid, !seed || (!hasRadio && last.uid !== seedAnchor)));
	});

	$effect(() => {
		if (!settings.autoplay) untrack(() => player.clearUpcoming('radio'));
	});
}
