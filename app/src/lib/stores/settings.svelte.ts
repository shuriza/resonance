export type ThemeChoice = 'dark' | 'light' | 'system';
export type PlayerMode = 'video' | 'cover' | 'audius';
/** Kualitas rilis di server Nada. Audio YouTube ditentukan YouTube sendiri. */
export type Quality = 'auto' | 'low' | 'normal' | 'high';

const INDONESIAN_ZONES = ['Asia/Jakarta', 'Asia/Pontianak', 'Asia/Makassar', 'Asia/Jayapura'];

/** Negara untuk rak dan tangga lagu: zona waktu Indonesia, lalu bahasa browser. */
function initialRegion(): string {
	if (INDONESIAN_ZONES.includes(Intl.DateTimeFormat().resolvedOptions().timeZone)) return 'ID';
	try {
		return new Intl.Locale(navigator.language).region ?? 'ID';
	} catch {
		return 'ID';
	}
}

/** Nilai pengaturan di localStorage. Isi yang tidak dikenali diganti `fallback`. */
function read<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
	const value = localStorage.getItem(`nada.${key}`);
	return allowed.includes(value as T) ? (value as T) : fallback;
}

const isOn = (key: string, fallback: boolean) => read(key, ['1', '0'], fallback ? '1' : '0') === '1';

class SettingsStore {
	theme = $state<ThemeChoice>(read('theme', ['dark', 'light', 'system'], 'dark'));
	quality = $state<Quality>(read('quality', ['auto', 'low', 'normal', 'high'], 'auto'));
	region = $state(/^[A-Z]{2}$/.exec(localStorage.getItem('nada.region') ?? '')?.[0] ?? initialRegion());
	/** Sambung dengan lagu serupa setelah antrean habis. */
	autoplay = $state(isOn('autoplay', true));
	musicFocus = $state(isOn('musicFocus', false));
	playerMode = $state(read<PlayerMode>('playerMode', ['video', 'cover', 'audius'], isOn('audioOnly', false) ? 'audius' : 'video'));
	/** Lewati intro, sponsor, dan bagian tanpa musik menurut data SponsorBlock. */
	skipSegments = $state(isOn('skipSegments', true));
	/** Pintasan satu huruf bisa mengganggu pengguna input suara, jadi bisa dimatikan. */
	shortcuts = $state(isOn('shortcuts', true));
	sceneMotion = $state(isOn('sceneMotion', true));
	/** Tema yang benar-benar dipakai setelah pilihan "ikuti sistem" diselesaikan. */
	resolvedTheme = $state<'dark' | 'light'>('dark');
	#media: MediaQueryList | null = null;

	get audioOnly() {
		return this.playerMode === 'audius';
	}

	#save(key: string, value: string | boolean) {
		localStorage.setItem(`nada.${key}`, typeof value === 'string' ? value : value ? '1' : '0');
	}

	setTheme(theme: ThemeChoice) {
		this.theme = theme;
		this.#save('theme', theme);
		this.apply();
	}

	setQuality(quality: Quality) {
		this.quality = quality;
		this.#save('quality', quality);
	}

	setRegion(region: string) {
		this.region = region;
		this.#save('region', region);
	}

	setAutoplay(on: boolean) {
		this.autoplay = on;
		this.#save('autoplay', on);
	}

	setMusicFocus(on: boolean) {
		this.musicFocus = on;
		this.#save('musicFocus', on);
	}

	setPlayerMode(mode: PlayerMode) {
		this.playerMode = mode;
		this.#save('playerMode', mode);
	}

	setSkipSegments(on: boolean) {
		this.skipSegments = on;
		this.#save('skipSegments', on);
	}

	setShortcuts(on: boolean) {
		this.shortcuts = on;
		this.#save('shortcuts', on);
	}

	setSceneMotion(on: boolean) {
		this.sceneMotion = on;
		this.#save('sceneMotion', on);
	}

	apply() {
		this.resolvedTheme = this.theme !== 'system' ? this.theme : this.#media?.matches === false ? 'light' : 'dark';
		document.documentElement.dataset.theme = this.resolvedTheme;
	}

	init() {
		this.#media = window.matchMedia('(prefers-color-scheme: dark)');
		this.#media.addEventListener('change', () => this.theme === 'system' && this.apply());
		this.apply();
	}
}

export const settings = new SettingsStore();
