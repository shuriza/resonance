import { mount, unmount } from 'svelte';
import { t } from '#lib/i18n/index.svelte.ts';

interface DocumentPictureInPicture {
	requestWindow(options: { width: number; height: number }): Promise<Window>;
}

const api = (globalThis as { documentPictureInPicture?: DocumentPictureInPicture }).documentPictureInPicture;

/** Jendela kecil yang tetap di atas aplikasi lain (Chrome dan Edge di komputer). Isinya kontrol dan
 * lirik; videonya tetap di halaman, karena bingkai YouTube tidak bisa dipindah tanpa dimuat ulang. */
class MiniWindow {
	readonly supported = !!api;
	open = $state(false);
	#window: Window | null = null;

	async toggle() {
		if (this.#window) return this.#window.close();
		if (!api) return;
		const win = await api.requestWindow({ width: 340, height: 420 });
		this.#window = win;
		this.open = true;
		copyStyles(win);
		const { default: MiniPlayer } = await import('#lib/components/player/MiniPlayer.svelte');
		const app = mount(MiniPlayer, { target: win.document.body });
		win.addEventListener('pagehide', () => {
			void unmount(app);
			this.#window = null;
			this.open = false;
		});
	}
}

function copyStyles(win: Window) {
	for (const sheet of document.styleSheets) {
		const style = win.document.createElement('style');
		style.textContent = [...sheet.cssRules].map((rule) => rule.cssText).join('\n');
		win.document.head.append(style);
	}
	const root = document.documentElement;
	win.document.title = t('app.name');
	win.document.documentElement.lang = root.lang;
	win.document.documentElement.dataset.theme = root.dataset.theme ?? 'dark';
	// Warna aksen karakter dipasang langsung di elemen <html>.
	win.document.documentElement.style.cssText = root.style.cssText;
}

export const miniWindow = new MiniWindow();
