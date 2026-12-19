import { request } from '#lib/api/client.ts';

/** Apakah server punya akun musisi, studio, dan sinkronisasi. Server ringan (tanpa database) dan
 * aplikasi yang dipakai tanpa server tidak punya. */
export const hasAccounts: Promise<boolean> = request<{ accounts: boolean }>('/v1/features', { auth: false }).then(
	(features) => features.accounts === true,
	() => false
);
