const KEY = 'nada.pencarian';
const LIMIT = 12;

function read(): string[] {
	try {
		const value = JSON.parse(localStorage.getItem(KEY) ?? '[]');
		return Array.isArray(value) ? value.filter((item) => typeof item === 'string') : [];
	} catch {
		return [];
	}
}

/** Pencarian terakhir di perangkat ini, terbaru di depan. */
class SearchHistory {
	items = $state.raw<string[]>(read());

	#save(items: string[]) {
		this.items = items;
		localStorage.setItem(KEY, JSON.stringify(items));
	}

	add(query: string) {
		const same = (item: string) => item.toLowerCase() === query.toLowerCase();
		this.#save([query, ...read().filter((item) => !same(item))].slice(0, LIMIT));
	}

	remove(query: string) {
		this.#save(read().filter((item) => item !== query));
	}

	clear() {
		this.#save([]);
	}
}

export const searches = new SearchHistory();
