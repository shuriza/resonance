import { ApiError } from '#lib/api/client.ts';
import { errorText } from '#lib/i18n/index.svelte.ts';

/** Daftar yang dimuat halaman demi halaman saat digulir. */
export class Pages<T> {
	items = $state.raw<T[]>([]);
	next = $state<string | null>(null);
	loading = $state(false);
	error = $state<string | null>(null);
	#load: ((next: string) => Promise<{ items: T[]; next?: string | null }>) | null = null;
	#generation = 0;

	/** Mulai dari halaman pertama yang sudah ada. */
	start(items: T[], next: string | null | undefined, load: (next: string) => Promise<{ items: T[]; next?: string | null }>) {
		this.#generation++;
		this.items = items;
		this.next = next ?? null;
		this.error = null;
		this.loading = false;
		this.#load = load;
	}

	more = async () => {
		if (!this.next || this.loading || !this.#load) return;
		const generation = this.#generation;
		this.loading = true;
		this.error = null;
		try {
			const page = await this.#load(this.next);
			if (generation !== this.#generation) return;
			this.items = [...this.items, ...page.items];
			// Halaman kosong berarti sumbernya berhenti, walau masih memberi sambungan.
			this.next = page.items.length ? (page.next ?? null) : null;
		} catch (err) {
			if (generation !== this.#generation) return;
			this.error = errorText(err instanceof ApiError ? err.code : null);
		} finally {
			if (generation === this.#generation) this.loading = false;
		}
	};
}
