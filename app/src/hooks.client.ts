import type { HandleClientError } from '@sveltejs/kit/hooks';
import { initErrorReporting, reportError } from '#lib/errors.ts';

initErrorReporting();

/** Hanya galat dari kode sendiri. Alamat yang tidak ada dan galat yang sudah ditangani halaman bukan
 * kerusakan aplikasi. */
export const handleError: HandleClientError = (caught) => {
	if (caught.kind === 'unknown') reportError(caught.error);
};
