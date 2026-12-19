<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { ApiError } from '#lib/api/client.ts';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { completeSignIn, OAuthError } from '#lib/oauth.ts';

	let error = $state<string | null>(null);

	// Berhasil masuk: tata letak grup ini yang membawa pengguna ke beranda.
	$effect(() => {
		const params = untrack(() => page.url.searchParams);
		void completeSignIn(params).catch((err) => {
			error = errorText(err instanceof OAuthError || err instanceof ApiError ? err.code : 'oauth_failed');
		});
	});
</script>

<svelte:head><title>{t('auth.signIn')} · {t('app.name')}</title></svelte:head>

{#if error}
	<h1 class="mb-4 font-display text-2xl font-semibold">{t('auth.notSignedIn')}</h1>
	<p role="alert">{error}</p>
	<a href={resolve('/(auth)/masuk')} class="btn btn-primary mt-6">{t('auth.backToSignIn')}</a>
{:else}
	<p role="status" class="text-dim">{t('auth.signingIn')}</p>
{/if}
