// See https://svelte.dev/docs/kit/types#app.d.ts
// for information about these interfaces
declare global {
	namespace App {
		// interface Error {}
		// interface Locals {}
		// interface PageData {}
		interface PageState {
			/** Panel layar penuh yang sedang menutupi halaman, lihat stores/ui.svelte.ts. */
			panel?: 'nowPlaying' | 'queue';
		}
		// interface Platform {}
	}
}

export {};
