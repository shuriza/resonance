<script lang="ts">
	import { resolve } from '$app/paths';
	import { ApiError } from '#lib/api/client.ts';
	import OAuthButtons from '#lib/components/OAuthButtons.svelte';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';

	let email = $state('');
	let password = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			await auth.login(email, password);
		} catch (err) {
			error = errorText(err instanceof ApiError ? err.code : null);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{t('auth.signIn')} · {t('app.name')}</title></svelte:head>

<h1 class="mb-6 font-display text-2xl font-semibold">{t('auth.signInTitle')}</h1>
<form class="space-y-4" onsubmit={submit}>
	<div>
		<label for="email" class="label">{t('auth.email')}</label>
		<input id="email" type="email" class="field" bind:value={email} autocomplete="email" required />
	</div>
	<div>
		<label for="password" class="label">{t('auth.password')}</label>
		<input id="password" type="password" class="field" bind:value={password} autocomplete="current-password" required />
	</div>
	{#if error}<p class="error-text" role="alert">{error}</p>{/if}
	<button type="submit" class="btn btn-primary w-full" disabled={busy}>{busy ? t('auth.signingIn') : t('auth.signIn')}</button>
</form>
<OAuthButtons />
<p class="mt-6 text-sm text-dim">
	{t('auth.toSignUp')}
	<a href={resolve('/(auth)/daftar')} class="font-semibold text-text underline underline-offset-4">{t('auth.toSignUpLink')}</a>
</p>
<div class="mt-8 border-t border-line pt-6">
	<p class="text-sm text-dim">{t('auth.optional')}</p>
	<a href={resolve('/(app)')} class="btn mt-3 w-full">{t('auth.keepListening')}</a>
</div>
