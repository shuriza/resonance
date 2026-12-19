<script lang="ts">
	import { ApiError } from '#lib/api/client.ts';
	import { authApi } from '#lib/api/endpoints.ts';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { OAuthError, oauthSupported, signInWith, type OAuthProvider } from '#lib/oauth.ts';
	import { platform } from '#lib/platform.ts';

	// Tombol hanya muncul untuk penyedia yang dikonfigurasi di server, jadi tidak pernah ada tombol mati.
	let providers = $state<OAuthProvider[]>([]);
	let busy = $state<OAuthProvider | null>(null);
	let error = $state<string | null>(null);

	$effect(() => {
		if (!oauthSupported) return;
		void authApi.providers().then(
			({ google, apple }) => {
				// App Store mewajibkan Apple bila ada login pihak ketiga lain.
				if (platform() === 'ios' && !apple) return;
				providers = [...(google ? ['google' as const] : []), ...(apple ? ['apple' as const] : [])];
			},
			() => undefined
		);
	});

	async function start(provider: OAuthProvider) {
		busy = provider;
		error = null;
		try {
			await signInWith(provider);
		} catch (err) {
			error = errorText(err instanceof OAuthError || err instanceof ApiError ? err.code : 'oauth_failed');
		} finally {
			busy = null;
		}
	}
</script>

{#if providers.length}
	<div class="mt-6 flex items-center gap-3 text-sm text-dim" aria-hidden="true">
		<span class="h-px flex-1 bg-line"></span>{t('auth.or')}<span class="h-px flex-1 bg-line"></span>
	</div>
	<div class="mt-4 space-y-3">
		{#each providers as provider (provider)}
			<button type="button" class="btn w-full" disabled={busy !== null} onclick={() => start(provider)}>
				{#if provider === 'google'}
					<svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true">
						<path
							fill="#4285F4"
							d="M17.64 9.2c0-.64-.06-1.25-.16-1.84H9v3.48h4.84a4.14 4.14 0 0 1-1.8 2.72v2.26h2.92a8.78 8.78 0 0 0 2.68-6.62z"
						/>
						<path
							fill="#34A853"
							d="M9 18c2.43 0 4.47-.8 5.96-2.18l-2.92-2.26c-.8.54-1.84.86-3.04.86-2.34 0-4.32-1.58-5.03-3.7H.96v2.33A9 9 0 0 0 9 18z"
						/>
						<path fill="#FBBC05" d="M3.97 10.72a5.4 5.4 0 0 1 0-3.44V4.95H.96a9 9 0 0 0 0 8.1l3.01-2.33z" />
						<path fill="#EA4335" d="M9 3.58c1.32 0 2.5.45 3.44 1.35l2.58-2.59A9 9 0 0 0 .96 4.95l3.01 2.33C4.68 5.16 6.66 3.58 9 3.58z" />
					</svg>
				{:else}
					<svg width="16" height="18" viewBox="0 0 16 18" fill="currentColor" aria-hidden="true">
						<path
							d="M13.2 9.55c-.02-2.03 1.66-3 1.73-3.05-.94-1.38-2.41-1.57-2.93-1.59-1.25-.13-2.44.73-3.07.73-.63 0-1.61-.71-2.65-.7-1.36.02-2.62.8-3.32 2.02-1.42 2.46-.36 6.1 1.02 8.1.67.97 1.48 2.07 2.53 2.03 1.02-.04 1.4-.66 2.63-.66s1.57.66 2.65.64c1.09-.02 1.79-.99 2.46-1.97.77-1.13 1.09-2.22 1.11-2.28-.02-.01-2.13-.82-2.16-3.27zM11.17 3.6c.56-.68.94-1.62.83-2.56-.81.03-1.79.54-2.37 1.22-.52.6-.98 1.56-.85 2.48.9.07 1.82-.46 2.39-1.14z"
						/>
					</svg>
				{/if}
				{busy === provider ? t('auth.waitingBrowser') : t(provider === 'google' ? 'auth.withGoogle' : 'auth.withApple')}
			</button>
		{/each}
	</div>
	{#if error}<p class="error-text mt-3" role="alert">{error}</p>{/if}
{/if}
