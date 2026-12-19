import { untrack } from 'svelte';
import { player } from './player.svelte.ts';

const FADE_MS = 8_000;

/** Pengatur waktu tidur: menjeda musik setelah sekian menit, atau setelah lagu ini selesai. */
class SleepStore {
	/** Waktu berhenti dalam milidetik Unix. */
	until = $state<number | null>(null);
	/** Berhenti setelah lagu dengan `uid` ini selesai. */
	afterTrack = $state<string | null>(null);
	now = $state(Date.now());

	get active(): boolean {
		return this.until !== null || this.afterTrack !== null;
	}

	get remainingMs(): number {
		return this.until === null ? 0 : Math.max(0, this.until - this.now);
	}

	startMinutes(minutes: number) {
		this.cancel();
		this.now = Date.now();
		this.until = this.now + minutes * 60_000;
	}

	startEndOfTrack() {
		this.cancel();
		this.afterTrack = player.current?.uid ?? null;
	}

	cancel() {
		this.until = null;
		this.afterTrack = null;
	}

	/** Dipanggil sekali dari layout utama. */
	start() {
		let volume: number | null = null;
		const restore = () => {
			if (volume !== null) player.setVolume(volume);
			volume = null;
		};
		$effect(() => {
			const until = this.until;
			if (until === null) return untrack(restore);
			const id = setInterval(() => {
				this.now = Date.now();
				const left = until - this.now;
				if (left <= 0) {
					player.pause();
					this.cancel();
				} else if (left < FADE_MS && player.isPlaying) {
					volume ??= player.snapshot.volume;
					player.setVolume(volume * (left / FADE_MS));
				}
			}, 500);
			return () => clearInterval(id);
		});

		const uid = $derived(player.current?.uid ?? null);
		let remaining = Infinity;
		$effect(() => {
			const next = uid;
			untrack(() => {
				if (this.afterTrack === null || next === this.afterTrack) return;
				// Lagu yang dilewati sendiri oleh pengguna bukan lagu yang selesai: ikuti lagu barunya.
				if (remaining > 3_000) {
					this.afterTrack = next;
					return;
				}
				player.pause();
				this.cancel();
			});
		});
		$effect(() => {
			const { positionMs, durationMs } = player.snapshot;
			remaining = durationMs ? durationMs - positionMs : Infinity;
		});
	}
}

export const sleep = new SleepStore();
