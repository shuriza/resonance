import { prefersReducedMotion } from 'svelte/motion';

/** Durasi transisi Svelte. Nol bila pengguna meminta gerak dikurangi; aturan CSS di layout.css tidak
 * menjangkau transisi ini karena berjalan lewat Web Animations API. */
export function ms(duration: number): number {
	return prefersReducedMotion.current ? 0 : duration;
}
