// Data pengguna yang hanya hidup di perangkat ini: disimpan di IndexedDB dan selalu sama di semua tab.

import { kvGet, kvUpdate, kvUpdateAll, type StorageChange } from '#lib/storage.ts';

const channel = typeof BroadcastChannel === 'undefined' ? null : new BroadcastChannel('nada.data');
const all = new Map<string, { reload(): Promise<void> }>();

channel?.addEventListener('message', (event) => void all.get(event.data as string)?.reload());

export class Stored<T> {
	current = $state.raw() as T;
	ready = $state(false);
	#key: string;
	#read: (value: unknown) => T;
	#pending = 0;
	#loading: Promise<void> | null = null;

	/** `read` mengubah isi penyimpanan (bisa kosong atau dari versi lama) menjadi nilai yang sah. */
	constructor(key: string, read: (value: unknown) => T) {
		this.#key = key;
		this.#read = read;
		this.current = read(undefined);
		all.set(key, this);
	}

	load(): Promise<void> {
		this.#loading ??= this.reload().then(() => void (this.ready = true));
		return this.#loading;
	}

	async reload() {
		const value = this.#read(await kvGet(this.#key));
		if (this.#pending === 0) this.current = value;
	}

	/** Ubah nilainya. `change` bisa dipanggil dua kali, jadi tidak boleh punya efek samping: sekali untuk
	 * tampilan yang langsung berubah, sekali terhadap isi penyimpanan terbaru. Mengembalikan `false`
	 * bila gagal disimpan. */
	async update(change: (value: T) => T): Promise<boolean> {
		await this.load();
		this.#pending++;
		this.current = change(this.current);
		const saved = await kvUpdate<T>(this.#key, (old) => change(this.#read(old)));
		this.#pending--;
		if (saved === undefined) {
			await this.reload();
			return false;
		}
		if (this.#pending === 0) this.current = saved;
		channel?.postMessage(this.#key);
		return true;
	}

	prepare(change: (value: T) => T): StorageChange {
		return { key: this.#key, change: (old) => change(this.#read(old)) };
	}

	static async commit(changes: StorageChange[]): Promise<boolean> {
		const saved = await kvUpdateAll(changes);
		if (!saved) return false;
		await Promise.all(changes.map(({ key }) => all.get(key)?.reload()));
		for (const { key } of changes) channel?.postMessage(key);
		return true;
	}
}
