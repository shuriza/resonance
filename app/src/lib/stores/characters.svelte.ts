import type { MessageKey } from '#lib/i18n/index.svelte.ts';
import { kvDelete, kvGet, kvSet } from '#lib/storage.ts';
import { accentPair } from '#lib/theme/color.ts';
import { ImageError, type PreparedImage } from '#lib/theme/image.ts';
import { presets } from '#lib/theme/presets.ts';

export interface CharacterScene {
	/** Bagian gambar yang harus tetap terlihat saat dipotong, 0..1 dari kiri atas (biasanya wajah). */
	focus: { x: number; y: number };
	/** Lebar dibagi tinggi. Gambar potret berdiri di sisi kanan, lanskap memenuhi layar. */
	ratio: number;
	/** Seniman atau pemilik gambar. */
	credit?: string;
	creditUrl?: string;
	image: string;
	thumb: string;
}

export interface Character extends CharacterScene {
	id: string;
	name: string;
	/** Warna dasar; varian malam dan siang dihitung `accentPair`. */
	accent: string;
	concept?: MessageKey;
	referenceUrl?: string;
	/** Ditambahkan pengguna di perangkat ini. */
	own: boolean;
	playing?: CharacterScene;
}

export type ScenePlace = 'home' | 'playing';

export function sceneFor(character: Character | null, place: ScenePlace): CharacterScene | null {
	return place === 'playing' ? (character?.playing ?? character) : character;
}

/** Bagian yang bisa diatur pengguna. */
export type CharacterDetails = Pick<Character, 'name' | 'accent' | 'focus' | 'credit'>;

type Stored = Omit<Character, 'image' | 'thumb' | 'own' | 'playing'>;

const ACTIVE_KEY = 'nada.karakter';
const LIST_KEY = 'karakter';
const blobKey = (id: string, kind: 'image' | 'thumb') => `karakter:${id}:${kind}`;

interface Active {
	id: string;
	accent: string;
}

function loadActive(): Active | null {
	try {
		const stored = localStorage.getItem(ACTIVE_KEY);
		if (stored !== null) return JSON.parse(stored) as Active | null;
	} catch {
		// Preferensi lama yang rusak kembali ke tema pertama.
	}
	const { id, accent } = presets[0];
	return { id, accent };
}

class CharacterStore {
	list = $state<Character[]>([...presets]);
	ready = $state(false);
	/** Aksen ikut disimpan agar warna langsung benar sebelum daftar karakter selesai dimuat. */
	#active = $state<Active | null>(loadActive());
	#loading: Promise<void> | null = null;

	get active(): Character | null {
		return this.list.find((c) => c.id === this.#active?.id) ?? null;
	}

	get accent(): string | null {
		if (this.ready) return this.active?.accent ?? null;
		return this.#active?.accent ?? null;
	}

	init(): Promise<void> {
		this.#loading ??= this.#load();
		return this.#loading;
	}

	async #load() {
		const [extra, own] = await Promise.all([loadExtraThemes(), this.#loadOwn()]);
		const presetIds = new Set(presets.map(({ id }) => id));
		this.list = [...presets, ...extra.filter(({ id }) => !presetIds.has(id)), ...own];
		this.ready = true;
	}

	async #loadOwn(): Promise<Character[]> {
		const stored = (await kvGet<Stored[]>(LIST_KEY)) ?? [];
		const loaded = await Promise.all(
			stored.map(async (item): Promise<Character | null> => {
				const [image, thumb] = await Promise.all([kvGet<Blob>(blobKey(item.id, 'image')), kvGet<Blob>(blobKey(item.id, 'thumb'))]);
				if (!(image instanceof Blob) || !(thumb instanceof Blob)) return null;
				return { ...item, own: true, image: URL.createObjectURL(image), thumb: URL.createObjectURL(thumb) };
			})
		);
		return loaded.filter((c) => c !== null);
	}

	#saveOwn() {
		const own = this.list
			.filter((c) => c.own)
			.map(({ id, name, accent, focus, ratio, credit, creditUrl }): Stored => ({
				id,
				name,
				accent,
				focus: { ...focus },
				ratio,
				credit,
				creditUrl
			}));
		return kvSet(LIST_KEY, own);
	}

	/** `null` untuk tampilan polos. Pilihan "polos" juga disimpan, supaya tidak kembali ke bawaan. */
	select(id: string | null) {
		const character = this.list.find((c) => c.id === id);
		const next = character ? { id: character.id, accent: character.accent } : null;
		localStorage.setItem(ACTIVE_KEY, JSON.stringify(next));
		this.#active = next;
	}

	async add(details: CharacterDetails, prepared: PreparedImage): Promise<string> {
		const id = crypto.randomUUID();
		const saved = (await kvSet(blobKey(id, 'image'), prepared.image)) && (await kvSet(blobKey(id, 'thumb'), prepared.thumb));
		if (!saved) {
			await this.#forget(id);
			throw new ImageError('storage_full');
		}
		const character: Character = {
			...details,
			id,
			ratio: prepared.ratio,
			own: true,
			image: URL.createObjectURL(prepared.image),
			thumb: URL.createObjectURL(prepared.thumb)
		};
		this.list.push(character);
		if (!(await this.#saveOwn())) {
			this.list = this.list.filter((item) => item.id !== id);
			URL.revokeObjectURL(character.image);
			URL.revokeObjectURL(character.thumb);
			await this.#forget(id);
			throw new ImageError('storage_full');
		}
		return id;
	}

	async update(id: string, details: CharacterDetails) {
		const character = this.list.find((c) => c.id === id && c.own);
		if (!character) return;
		Object.assign(character, details);
		if (this.#active?.id === id) this.select(id);
		await this.#saveOwn();
	}

	async remove(id: string) {
		const character = this.list.find((c) => c.id === id && c.own);
		if (!character) return;
		this.list = this.list.filter((c) => c.id !== id);
		if (this.#active?.id === id) this.select(null);
		URL.revokeObjectURL(character.image);
		URL.revokeObjectURL(character.thumb);
		await this.#saveOwn();
		await this.#forget(id);
	}

	async #forget(id: string) {
		await Promise.all([kvDelete(blobKey(id, 'image')), kvDelete(blobKey(id, 'thumb'))]);
	}

	/** Pasang warna aksen karakter ke token CSS; tanpa karakter, token bawaan di layout.css berlaku. */
	applyAccent(theme: 'dark' | 'light') {
		const style = document.documentElement.style;
		if (!this.accent) {
			style.removeProperty('--accent');
			style.removeProperty('--on-accent');
			return;
		}
		const tokens = accentPair(this.accent)[theme];
		style.setProperty('--accent', tokens.accent);
		style.setProperty('--on-accent', tokens.onAccent);
	}
}

async function loadExtraThemes(): Promise<Character[]> {
	try {
		const response = await fetch('/tema/tema.json');
		// Server SPA membalas berkas yang tidak ada dengan index.html.
		if (!response.ok || !response.headers.get('content-type')?.includes('json')) return [];
		const items = (await response.json()) as (Stored & { file: string })[];
		return items.map(({ file, ...item }) => ({ ...item, own: false, image: `/tema/${file}.webp`, thumb: `/tema/${file}-kecil.webp` }));
	} catch {
		return [];
	}
}

export const characters = new CharacterStore();
