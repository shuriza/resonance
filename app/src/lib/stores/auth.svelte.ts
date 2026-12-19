// Akun opsional untuk musisi dan sinkronisasi antarperangkat; mendengarkan tidak butuh akun.
// Token disimpan di localStorage agar bertahan saat aplikasi dibuka ulang; CSP ketat di aplikasi desktop
// dan tidak adanya HTML dari pengguna mengurangi risiko XSS. Di aplikasi Tauri token juga dipegang sisi
// Rust, dan hanya sisi itu yang memperbaruinya.

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { API_BASE, ApiError, configureAuth, type AuthResponse, type User } from '#lib/api/client.ts';
import { authApi, meApi } from '#lib/api/endpoints.ts';
import { isTauri } from '#lib/platform.ts';

const SESSION_KEY = 'nada.session';
const REFRESH_LOCK = 'nada.refresh';

interface Session {
	user: User;
	accessToken: string;
	refreshToken: string;
	/** Milidetik Unix saat access token kedaluwarsa. */
	expiresAt: number;
}

/** Token di sisi Rust (src-tauri/src/api.rs). Di aplikasi Tauri hanya Rust yang memperbarui token, karena
 * WebView tertidur saat aplikasi ponsel memutar musik di latar belakang. */
interface NativeSession {
	baseUrl: string;
	accessToken: string;
	refreshToken: string;
	expiresAt: number;
}

function toNative(session: Session | null): NativeSession | null {
	if (!session) return null;
	const { accessToken, refreshToken, expiresAt } = session;
	return { baseUrl: API_BASE, accessToken, refreshToken, expiresAt };
}

function loadSession(): Session | null {
	try {
		const raw = localStorage.getItem(SESSION_KEY);
		return raw ? (JSON.parse(raw) as Session) : null;
	} catch {
		return null;
	}
}

function inLock<T>(name: string, run: () => Promise<T>): Promise<T> {
	return navigator.locks ? (navigator.locks.request(name, run) as Promise<T>) : run();
}

class AuthStore {
	session = $state<Session | null>(loadSession());
	#refreshing: Promise<boolean> | null = null;
	#timer: ReturnType<typeof setTimeout> | undefined;

	get user(): User | null {
		return this.session?.user ?? null;
	}

	get signedIn(): boolean {
		return this.session !== null;
	}

	get isArtist(): boolean {
		return !!this.session?.user.artistId;
	}

	get isAdmin(): boolean {
		return this.session?.user.role === 'admin';
	}

	token(): string | null {
		return this.session?.accessToken ?? null;
	}

	#store(session: Session | null) {
		this.#keep(session);
		if (isTauri) void invoke('session_set', { session: toNative(session) });
	}

	#keep(session: Session | null) {
		this.session = session;
		if (session) localStorage.setItem(SESSION_KEY, JSON.stringify(session));
		else localStorage.removeItem(SESSION_KEY);
		this.#schedule();
	}

	/** Pakai token yang diperbarui sisi Rust. */
	#adopt({ accessToken, refreshToken, expiresAt }: NativeSession) {
		if (this.session) this.#keep({ ...this.session, accessToken, refreshToken, expiresAt });
	}

	#accept(response: AuthResponse) {
		this.#store({
			user: response.user,
			accessToken: response.tokens.accessToken,
			refreshToken: response.tokens.refreshToken,
			expiresAt: Date.now() + response.tokens.expiresIn * 1000
		});
	}

	/** Perbarui token satu menit sebelum kedaluwarsa agar pemutaran tidak terputus. */
	#schedule() {
		clearTimeout(this.#timer);
		if (!this.session) return;
		const wait = Math.max(5_000, this.session.expiresAt - Date.now() - 60_000);
		this.#timer = setTimeout(() => void this.refresh(), wait);
	}

	async login(email: string, password: string) {
		this.#accept(await authApi.login({ email, password }));
	}

	async register(name: string, email: string, password: string, locale: string) {
		this.#accept(await authApi.register({ name, email, password, locale }));
	}

	/** Selesaikan masuk lewat Google atau Apple (lihat lib/oauth.ts). */
	async exchange(code: string, verifier: string) {
		this.#accept(await authApi.exchange(code, verifier));
	}

	/** Satu permintaan refresh sekaligus, walau banyak panggilan API atau tab membutuhkannya bersamaan. */
	refresh(): Promise<boolean> {
		this.#refreshing ??= (isTauri ? this.#rotateNative() : inLock(REFRESH_LOCK, () => this.#rotate())).finally(() => {
			this.#refreshing = null;
		});
		return this.#refreshing;
	}

	/** Perbarui hanya bila access token hampir atau sudah kedaluwarsa. */
	async ensureFresh(): Promise<void> {
		if (this.session && this.session.expiresAt - Date.now() < 60_000) await this.refresh();
	}

	async #rotate(): Promise<boolean> {
		const current = this.session;
		if (!current) return false;
		const saved = loadSession();
		if (saved && saved.refreshToken !== current.refreshToken) {
			// Tab lain sudah memperbarui selagi tab ini menunggu giliran.
			this.session = saved;
			this.#schedule();
			return true;
		}
		try {
			const tokens = await authApi.refresh(current.refreshToken);
			if (this.session?.refreshToken !== current.refreshToken) return this.signedIn;
			this.#store({
				...this.session,
				accessToken: tokens.accessToken,
				refreshToken: tokens.refreshToken,
				expiresAt: Date.now() + tokens.expiresIn * 1000
			});
			return true;
		} catch (err) {
			if (err instanceof ApiError && err.status === 401) this.#store(null);
			return false;
		}
	}

	async #rotateNative(): Promise<boolean> {
		if (!this.session) return false;
		try {
			this.#adopt(await invoke<NativeSession>('session_refresh', { stale: this.session.accessToken }));
			return true;
		} catch (code) {
			if (code === 'signin_required') this.#store(null);
			return false;
		}
	}

	/** Samakan sesi dengan sisi Rust, yang bisa lebih baru bila aplikasi terakhir ditutup saat memutar
	 * di latar belakang. */
	async #connectNative() {
		await listen<NativeSession | null>('session://changed', ({ payload }) => (payload ? this.#adopt(payload) : this.#keep(null)));
		const native = await invoke<NativeSession | null>('session_restore');
		if (this.session && native?.baseUrl === API_BASE) this.#adopt(native);
		else await invoke('session_set', { session: toNative(this.session) });
		await this.ensureFresh();
	}

	async reloadUser() {
		if (!this.session) return;
		const user = await meApi.get();
		this.#store({ ...this.session, user });
	}

	setUser(user: User) {
		if (this.session) this.#store({ ...this.session, user });
	}

	async logout() {
		const refreshToken = this.session?.refreshToken;
		this.#store(null);
		if (refreshToken) await authApi.logout(refreshToken).catch(() => undefined);
	}

	/** Sesi dicabut di server (akun dihapus atau token dipakai ulang). */
	expire() {
		this.#store(null);
	}

	init() {
		configureAuth({ token: () => this.token(), refresh: () => this.refresh(), expired: () => this.expire() });
		// Masuk, keluar, dan token baru di satu tab berlaku juga di tab lain.
		window.addEventListener('storage', (event) => {
			if (event.key !== SESSION_KEY) return;
			this.session = loadSession();
			this.#schedule();
		});
		this.#schedule();
		void (isTauri ? this.#connectNative() : this.ensureFresh());
	}
}

export const auth = new AuthStore();
