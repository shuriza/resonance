<script lang="ts">
	import { resolve } from '$app/paths';
	import { ApiError } from '#lib/api/client.ts';
	import OAuthButtons from '#lib/components/OAuthButtons.svelte';
	import { errorText, i18n, t } from '#lib/i18n/index.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';

	let name = $state('');
	let email = $state('');
	let password = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			await auth.register(name, email, password, i18n.locale);
		} catch (err) {
			error = errorText(err instanceof ApiError ? err.code : null);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{t('auth.signUp')} · {t('app.name')}</title></svelte:head>

<h1 class="mb-6 font-display text-2xl font-semibold">{t('auth.signUpTitle')}</h1>
<form class="space-y-4" onsubmit={submit}>
	<div>
		<label for="name" class="label">{t('auth.name')}</label>
		<input id="name" class="field" bind:value={name} autocomplete="name" maxlength="100" required />
	</div>
	<div>
		<label for="email" class="label">{t('auth.email')}</label>
		<input id="email" type="email" class="field" bind:value={email} autocomplete="email" required />
	</div>
	<div>
		<label for="password" class="label">{t('auth.password')}</label>
		<input
			id="password"
			type="password"
			class="field"
			bind:value={password}
			autocomplete="new-password"
			minlength="8"
			aria-describedby="pw-hint"
			required
		/>
		<p id="pw-hint" class="hint">{t('auth.passwordHint')}</p>
	</div>
	{#if error}<p class="error-text" role="alert">{error}</p>{/if}
	<button type="submit" class="btn btn-primary w-full" disabled={busy}>{t('auth.signUp')}</button>
</form>
<OAuthButtons />
<p class="mt-6 text-sm text-dim">
	{t('auth.toSignIn')}
	<a href={resolve('/(auth)/masuk')} class="font-semibold text-text underline underline-offset-4">{t('auth.toSignInLink')}</a>
</p>
