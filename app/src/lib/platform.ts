export type PlatformName = 'web' | 'windows' | 'macos' | 'linux' | 'android' | 'ios';

const ua = typeof navigator === 'undefined' ? '' : navigator.userAgent;

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
export const isMobileApp = isTauri && /Android|iPhone|iPad/i.test(ua);
export const isDesktopApp = isTauri && !isMobileApp;
/** File lokal dibaca langsung oleh mesin pemutar Rust, hanya ada di aplikasi desktop. */
export const supportsLocalFiles = isDesktopApp;

export function platform(): PlatformName {
	if (!isTauri) return 'web';
	if (/Android/i.test(ua)) return 'android';
	if (/iPhone|iPad/i.test(ua)) return 'ios';
	if (/Windows/i.test(ua)) return 'windows';
	if (/Mac OS X|Macintosh/i.test(ua)) return 'macos';
	return 'linux';
}

/** Nama perangkat yang tampil di daftar perangkat sinkronisasi. */
export function deviceName(): string {
	const os = /Windows/i.test(ua)
		? 'Windows'
		: /Android/i.test(ua)
			? 'Android'
			: /iPhone/i.test(ua)
				? 'iPhone'
				: /iPad/i.test(ua)
					? 'iPad'
					: /Mac OS X|Macintosh/i.test(ua)
						? 'macOS'
						: 'Linux';
	if (isTauri) return `Nada ${os}`;
	const browser = /Edg\//.test(ua)
		? 'Edge'
		: /Firefox\//.test(ua)
			? 'Firefox'
			: /Chrome\//.test(ua)
				? 'Chrome'
				: /Safari\//.test(ua)
					? 'Safari'
					: 'Browser';
	return `${browser}, ${os}`;
}

const DEVICE_KEY = 'nada.deviceId';

export function deviceId(): string {
	let id = localStorage.getItem(DEVICE_KEY);
	if (!id) {
		id = crypto.randomUUID();
		localStorage.setItem(DEVICE_KEY, id);
	}
	return id;
}
