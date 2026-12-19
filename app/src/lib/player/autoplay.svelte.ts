import { untrack } from 'svelte';
import { player } from '#lib/stores/player.svelte.ts';
import { settings } from '#lib/stores/settings.svelte.ts';
import { fromYouTube, videoIdOf } from '#lib/tracks.ts';
import { ytApi } from '#lib/yt/api.ts';

/** Antrean disambung saat sisa lagunya tinggal segini. */
const LOW = 3;

/** Radio: sambung antrean dengan lagu yang mirip lagu terakhirnya, selama pengguna tidak mengulang
 * antrean. Dipanggil sekali dari layout utama. */
export function useAutoplay() {
	let seed: string | null = null;
	let next: string | null = null;
	let busy = false;

	async function extend(from: string, anchor: string, fresh: boolean) {
		busy = true;
		if (fresh) [seed, next] = [from, null];
		try {
			const page = await ytApi.radio(seed ?? from, next ?? undefined);
			if (!settings.autoplay || !player.queue.items.some((item) => item.uid === anchor)) {
				seed = null;
				return;
			}
			const revision = player.queue.revision;
			player.extendRadio(page.tracks.map(fromYouTube));
			next = page.next ?? null;
			// Sambungan yang habis atau isinya sudah pernah diputar: mulai lagi dari lagu terakhir.
			if (!next || player.queue.revision === revision) seed = null;
		} catch {
			// Gagal mengambil radio tidak perlu mengganggu lagu yang sedang diputar; dicoba lagi pada
			// lagu berikutnya.
			seed = null;
		} finally {
			busy = false;
		}
	}

	$effect(() => {
		const { items, current, repeat } = player.queue;
		const active = player.isPlaying || player.isBusy;
		if (!settings.autoplay || !active || repeat !== 'off' || current === undefined || busy) return;
		if (items.length - 1 - current >= LOW) return;
		const last = items.findLast((item) => item.track.source.kind === 'youtube');
		const videoId = videoIdOf(last?.track);
		const hasRadio = items.some((item) => item.origin === 'radio');
		if (videoId && last) untrack(() => void extend(videoId, last.uid, !seed || !hasRadio));
	});

	$effect(() => {
		if (!settings.autoplay) untrack(() => player.clearUpcoming('radio'));
	});
}
