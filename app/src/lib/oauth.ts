// Masuk lewat Google atau Apple. Aplikasi membuka halaman masuk penyedia lewat server Nada, lalu menukar
// kode sekali pakai yang kembali dengan sesi. PKCE mengikat kode itu ke aplikasi yang memulai.
// Web memakai pengalihan halaman; aplikasi membuka browser sistem dan menunggu di sisi Rust.

import { invoke } from '@tauri-apps/api/core';
import { API_BASE } from '#lib/api/client.ts';
import { i18n } from '#lib/i18n/index.svelte.ts';
import { isTauri } from '#lib/platform.ts';
import { auth } from '#lib/stores/auth.svelte.ts';

export type OAuthProvider = 'google' | 'apple';

/** `code` memakai kunci galat yang diterjemahkan `errorText`. */
export class OAuthError extends Error {
	constructor(public code: string) {
		super(code);
	}
}

interface Pending {
	verifier: string;
	state: string;
}

const PENDING_KEY = 'nada.oauth';

/** PKCE butuh Web Crypto, yang hanya ada di HTTPS, localhost, dan aplikasi. */
export const oauthSupported = typeof crypto !== 'undefined' && !!crypto.subtle;

function base64url(bytes: Uint8Array): string {
	return btoa(String.fromCharCode(...bytes))
		.replaceAll('+', '-')
		.replaceAll('/', '_')
		.replaceAll('=', '');
}

const randomToken = () => base64url(crypto.getRandomValues(new Uint8Array(32)));

export async function codeChallenge(verifier: string): Promise<string> {
	return base64url(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier))));
}

/** Di web halaman berpindah ke penyedia dan fungsi ini tidak pernah selesai. Di aplikasi fungsi ini
 * selesai setelah pengguna masuk di browser. */
export async function signInWith(provider: OAuthProvider): Promise<void> {
	const pending: Pending = { verifier: randomToken(), state: randomToken() };
	const query = new URLSearchParams({ code_challenge: await codeChallenge(pending.verifier), state: pending.state, locale: i18n.locale });
	const start = `${API_BASE}/v1/auth/oauth/${provider}/start`;
	if (isTauri) {
		const result = await invoke<string>('oauth_sign_in', { start, query: query.toString(), locale: i18n.locale }).catch((code) => {
			throw new OAuthError(typeof code === 'string' ? code : 'oauth_failed');
		});
		await finish(new URLSearchParams(result), pending);
		return;
	}
	sessionStorage.setItem(PENDING_KEY, JSON.stringify(pending));
	query.set('redirect_uri', `${location.origin}/masuk/selesai`);
	location.assign(`${start}?${query}`);
	await new Promise(() => {});
}

/** Dipanggil halaman `/masuk/selesai` dengan query dari server. */
export async function completeSignIn(params: Pick<URLSearchParams, 'get'>): Promise<void> {
	const raw = sessionStorage.getItem(PENDING_KEY);
	sessionStorage.removeItem(PENDING_KEY);
	if (!raw) throw new OAuthError('oauth_failed');
	await finish(params, JSON.parse(raw) as Pending);
}

async function finish(params: Pick<URLSearchParams, 'get'>, pending: Pending): Promise<void> {
	if (params.get('state') !== pending.state) throw new OAuthError('oauth_failed');
	const code = params.get('code');
	if (!code) throw new OAuthError(params.get('error') ?? 'oauth_failed');
	await auth.exchange(code, pending.verifier);
}
