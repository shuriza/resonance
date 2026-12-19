import { ApiError } from '#lib/api/client.ts';
import { errorText } from '#lib/i18n/index.svelte.ts';

/** Bagian halaman yang permintaan terakhirnya gagal. Server mati menggagalkan semuanya sekaligus,
 * jadi satu tombol "Coba lagi", atau koneksi yang pulih, mencoba semuanya. */
const failed = new Set<{ reload(): void }>();

function retryFailed() {
	for (const resource of [...failed]) resource.reload();
}

if (typeof window !== 'undefined') window.addEventListener('online', retryFailed);

/** Data halaman dengan tiga keadaan: memuat, galat (bisa dicoba lagi), dan siap. Hasil dari
 * permintaan lama dibuang bila permintaan baru sudah berjalan (misalnya pindah album cepat).
 * Dibuat saat inisialisasi komponen dan ikut dibersihkan bersamanya. */
export class Resource<T> {
	data = $state.raw<T | null>(null);
	code = $state<string | null>(null);
	loading = $state(false);
	#sequence = 0;
	#loader: (() => Promise<T>) | null = null;

	constructor() {
		$effect(() => () => {
			this.#sequence++;
			failed.delete(this);
		});
	}

	get error(): string | null {
		return this.code ? errorText(this.code) : null;
	}

	async load(loader: () => Promise<T>) {
		this.#loader = loader;
		const sequence = ++this.#sequence;
		this.loading = true;
		this.code = null;
		failed.delete(this);
		try {
			const data = await loader();
			if (sequence === this.#sequence) this.data = data;
		} catch (err) {
			if (sequence !== this.#sequence) return;
			this.code = err instanceof ApiError ? err.code : 'generic';
			failed.add(this);
		} finally {
			if (sequence === this.#sequence) this.loading = false;
		}
	}

	reload() {
		if (this.#loader) void this.load(this.#loader);
	}

	retry = retryFailed;
}
