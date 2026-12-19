import { untrack } from 'svelte';
import { t } from '#lib/i18n/index.svelte.ts';
import { player } from '#lib/stores/player.svelte.ts';
import { toasts } from '#lib/stores/toast.svelte.ts';
import { fromYouTube, trackKey } from '#lib/tracks.ts';
import { ytApi } from '#lib/yt/api.ts';
import { bestMatch } from '#lib/yt/match.ts';

/** Berhenti setelah sekian lagu gagal berturut-turut, supaya antrean tidak habis dilewati. */
const MAX_FAILURES = 3;

/** Sebagian video dilarang diputar di luar YouTube atau sudah dihapus. Cari versi lain dari lagu yang
 * sama; bila tidak ada, lanjut ke lagu berikutnya. Dipanggil sekali dari layout utama. */
export function useFallback() {
	const tried = new Set<string>();
	let failures = 0;

	async function recover() {
		const { current } = player;
		if (!current) return;
		const { track, uid } = current;
		const key = trackKey(track.source);
		if (!tried.has(key)) {
			tried.add(key);
			const found = await ytApi.search(`${track.title} ${track.artist}`, 'songs').then(
				(page) => bestMatch(track, page.tracks),
				() => null
			);
			if (player.current?.uid !== uid) return;
			if (found && !tried.has(`yt:${found.id}`)) {
				player.replaceCurrent({ ...track, ...fromYouTube(found) });
				return;
			}
		}
		failures++;
		const upcoming = player.queue.items.length - 1 - (player.queue.current ?? 0);
		if (failures > MAX_FAILURES || upcoming < 1) return;
		toasts.show(t('player.skippedBlocked', { title: track.title }));
		player.next();
	}

	const playing = $derived(player.isPlaying);
	const blocked = $derived(player.snapshot.status === 'error' && player.snapshot.error === 'video_blocked' ? player.current?.uid : null);
	$effect(() => {
		if (playing) failures = 0;
		if (blocked) untrack(() => void recover());
	});
}
