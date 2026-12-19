// Penyimpanan kunci-nilai di IndexedDB untuk data yang bisa besar (antrean pemutar web, gambar tema).
// Jatuh ke localStorage bila IndexedDB tidak tersedia (misalnya mode privat lama).

const DB_NAME = 'nada';
const STORE = 'kv';

let dbPromise: Promise<IDBDatabase | null> | null = null;

function open(): Promise<IDBDatabase | null> {
	if (dbPromise) return dbPromise;
	dbPromise = new Promise((resolve) => {
		if (typeof indexedDB === 'undefined') return resolve(null);
		const request = indexedDB.open(DB_NAME, 1);
		request.onupgradeneeded = () => request.result.createObjectStore(STORE);
		request.onsuccess = () => resolve(request.result);
		request.onerror = () => resolve(null);
	});
	return dbPromise;
}

function run<T>(mode: IDBTransactionMode, action: (store: IDBObjectStore) => IDBRequest<T>): Promise<T | undefined> {
	return open().then(
		(db) =>
			new Promise((resolve) => {
				if (!db) return resolve(undefined);
				const request = action(db.transaction(STORE, mode).objectStore(STORE));
				request.onsuccess = () => resolve(request.result);
				request.onerror = () => resolve(undefined);
			})
	);
}

export async function kvGet<T>(key: string): Promise<T | undefined> {
	const db = await open();
	if (!db) {
		const raw = localStorage.getItem(`nada.kv.${key}`);
		return raw ? (JSON.parse(raw) as T) : undefined;
	}
	return run<T>('readonly', (s) => s.get(key) as IDBRequest<T>);
}

/** `false` bila gagal disimpan, misalnya karena ruang penyimpanan browser habis. */
export async function kvSet(key: string, value: unknown): Promise<boolean> {
	const db = await open();
	if (!db) {
		if (value instanceof Blob) return false;
		try {
			localStorage.setItem(`nada.kv.${key}`, JSON.stringify(value));
			return true;
		} catch {
			return false;
		}
	}
	return (await run('readwrite', (s) => s.put(value, key))) !== undefined;
}

export async function kvDelete(key: string): Promise<void> {
	const db = await open();
	if (!db) {
		localStorage.removeItem(`nada.kv.${key}`);
		return;
	}
	await run('readwrite', (s) => s.delete(key));
}

/** Baca lalu tulis dalam satu transaksi, supaya dua tab tidak saling menimpa. Mengembalikan nilai yang
 * tersimpan, atau `undefined` bila gagal (misalnya ruang penyimpanan habis). */
export async function kvUpdate<T>(key: string, change: (old: T | undefined) => T): Promise<T | undefined> {
	const saved = await kvUpdateAll([{ key, change: (old) => change(old as T | undefined) }]);
	return saved?.get(key) as T | undefined;
}

export interface StorageChange {
	key: string;
	change: (old: unknown) => unknown;
}

export async function kvUpdateAll(changes: StorageChange[]): Promise<Map<string, unknown> | undefined> {
	const db = await open();
	const pending = new Map<string, unknown>();
	if (!db) {
		const written = new Map<string, string | null>();
		try {
			for (const { key, change } of changes) {
				const name = `nada.kv.${key}`;
				const old = localStorage.getItem(name);
				const next = change(old === null ? undefined : JSON.parse(old));
				localStorage.setItem(name, JSON.stringify(next));
				written.set(name, old);
				pending.set(key, next);
			}
			return pending;
		} catch {
			for (const [name, old] of [...written].reverse()) {
				if (old === null) localStorage.removeItem(name);
				else localStorage.setItem(name, old);
			}
			return undefined;
		}
	}
	return new Promise((resolve) => {
		const transaction = db.transaction(STORE, 'readwrite');
		const store = transaction.objectStore(STORE);
		for (const { key, change } of changes) {
			const read = store.get(key);
			read.onsuccess = () => {
				try {
					const next = change(read.result);
					store.put(next, key);
					pending.set(key, next);
				} catch {
					transaction.abort();
				}
			};
		}
		transaction.oncomplete = () => resolve(pending);
		transaction.onabort = () => resolve(undefined);
	});
}
