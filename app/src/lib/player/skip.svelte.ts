import { t, type MessageKey } from '#lib/i18n/index.svelte.ts';
import { fetchSegments, type Segment } from '#lib/sponsorblock.ts';
import { player } from '#lib/stores/player.svelte.ts';
import { settings } from '#lib/stores/settings.svelte.ts';
import { toasts } from '#lib/stores/toast.svelte.ts';
import { videoIdOf } from '#lib/tracks.ts';

/** Lewati bagian yang bukan musik. Dipanggil sekali dari layout utama. */
export function useSegmentSkip() {
	const videoId = $derived(settings.skipSegments && player.usesYouTube ? videoIdOf(player.track) : null);
	let segments = $state.raw<Segment[]>([]);
	/** Bagian yang diminta pengguna untuk tetap diputar. */
	let kept = new Set<string>();

	$effect(() => {
		segments = [];
		kept = new Set();
		if (!videoId) return;
		const controller = new AbortController();
		fetchSegments(videoId, controller.signal).then(
			(found) => !controller.signal.aborted && (segments = found),
			() => undefined
		);
		return () => controller.abort();
	});

	$effect(() => {
		if (!segments.length || !player.isPlaying) return;
		const id = setInterval(() => {
			const position = player.positionAt(performance.now());
			// Hanya saat pemutaran baru memasuki bagian itu. Pengguna yang sengaja menggeser ke
			// tengahnya tidak dilempar keluar lagi.
			const segment = segments.find((s) => position >= s.startMs && position < Math.min(s.startMs + 2_000, s.endMs - 500));
			if (segment && !kept.has(segment.id)) skip(segment);
		}, 250);
		return () => clearInterval(id);
	});

	function skip(segment: Segment) {
		const duration = player.snapshot.durationMs;
		const toEnd = !!duration && segment.endMs >= duration - 1_500;
		if (toEnd) player.next();
		else player.seek(segment.endMs);
		const undo = () => {
			kept.add(segment.id);
			player.seek(segment.startMs);
		};
		toasts.show(
			t('skip.done', { part: t(`skip.${segment.category}` as MessageKey), n: Math.round((segment.endMs - segment.startMs) / 1000) }),
			{ action: toEnd ? undefined : { label: t('skip.undo'), run: undo } }
		);
	}
}
