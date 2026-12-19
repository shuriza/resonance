import { history } from '#lib/stores/history.svelte.ts';
import { player } from '#lib/stores/player.svelte.ts';
import { listenThreshold, type TrackRef } from './types.ts';

/** Lagu yang langsung dilewati tidak masuk riwayat. */
const MINIMUM_MS = 5_000;
const FLUSH_EVERY_MS = 15_000;

/** Catat riwayat dari pemutar mana pun: web, aplikasi desktop, atau ponsel. Dipanggil sekali dari
 * layout utama. */
export function useListeningHistory() {
	let active: { uid: string; track: TrackRef; at: number; ms: number; flushed: number } | null = null;
	let lastTick = performance.now();
	let lastPosition = 0;

	function flush() {
		if (!active || active.ms < MINIMUM_MS || active.ms === active.flushed) return;
		active.flushed = active.ms;
		void history.record(active.track, active.at, active.ms);
	}

	function tick() {
		const now = performance.now();
		// Tab di latar belakang berdetak lebih jarang, jadi selisihnya dihitung dari jam.
		const elapsed = now - lastTick;
		lastTick = now;
		const { current } = player;
		const position = player.positionAt(now);
		const restarted = active && position < 3_000 && lastPosition - position > 5_000 && active.ms >= listenThreshold(active.track.durationMs);
		lastPosition = position;
		if (current?.uid !== active?.uid || restarted) {
			flush();
			active = current ? { uid: current.uid, track: current.track, at: Date.now(), ms: 0, flushed: 0 } : null;
		}
		if (!active || !player.isPlaying) return;
		active.ms += Math.min(elapsed, 65_000);
		if (active.ms - active.flushed >= (active.flushed ? FLUSH_EVERY_MS : MINIMUM_MS)) flush();
	}

	$effect(() => {
		const id = setInterval(tick, 1000);
		window.addEventListener('pagehide', flush);
		return () => {
			clearInterval(id);
			window.removeEventListener('pagehide', flush);
			flush();
		};
	});
}
