<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { API_BASE, ApiError } from '#lib/api/client.ts';
	import { meApi } from '#lib/api/endpoints.ts';
	import CharacterCredit from '#lib/components/CharacterCredit.svelte';
	import CharacterPicker from '#lib/components/CharacterPicker.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Switch from '#lib/components/Switch.svelte';
	import PlayerMode from '#lib/components/player/PlayerMode.svelte';
	import { hasAccounts } from '#lib/features.ts';
	import { errorText, i18n, setLocale, t, type Locale, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { isTauri } from '#lib/platform.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { characters } from '#lib/stores/characters.svelte.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import { settings, type Quality, type ThemeChoice } from '#lib/stores/settings.svelte.ts';
	import { sync } from '#lib/stores/sync.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	const themes: { value: ThemeChoice; label: MessageKey }[] = [
		{ value: 'dark', label: 'settings.themeDark' },
		{ value: 'light', label: 'settings.themeLight' },
		{ value: 'system', label: 'settings.themeSystem' }
	];
	const qualities: { value: Quality; label: MessageKey; hint: MessageKey }[] = [
		{ value: 'auto', label: 'settings.qualityAuto', hint: 'settings.qualityAutoHint' },
		{ value: 'low', label: 'settings.qualityLow', hint: 'settings.qualityLowHint' },
		{ value: 'normal', label: 'settings.qualityNormal', hint: 'settings.qualityNormalHint' },
		{ value: 'high', label: 'settings.qualityHigh', hint: 'settings.qualityHighHint' }
	];
	const character = $derived(characters.active);

	let characterPickerOpen = $state(false);
	let deleting = $state(false);
	let password = $state('');
	let deleteError = $state<string | null>(null);
	let busy = $state(false);

	function chooseLocale(locale: Locale) {
		setLocale(locale);
		if (auth.signedIn)
			void meApi.update({ locale }).then(
				(user) => auth.setUser(user),
				() => undefined
			);
	}

	async function exportData() {
		busy = true;
		try {
			const data = await meApi.exportData();
			const url = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' }));
			const link = document.createElement('a');
			link.href = url;
			link.download = 'resonance-data.json';
			link.click();
			URL.revokeObjectURL(url);
			toasts.show(t('settings.exported'));
		} catch (err) {
			toasts.error(errorText(err instanceof ApiError ? err.code : null));
		} finally {
			busy = false;
		}
	}

	async function signOut() {
		player.clear();
		await auth.logout();
		void goto(resolve('/(auth)/masuk'));
	}

	async function deleteAccount(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		deleteError = null;
		try {
			await meApi.remove(password || undefined);
			player.clear();
			auth.expire();
			deleting = false;
			toasts.show(t('settings.deleted'));
			void goto(resolve('/(auth)/masuk'));
		} catch (err) {
			deleteError =
				err instanceof ApiError && err.status === 403
					? t('errors.invalid_credentials')
					: errorText(err instanceof ApiError ? err.code : null);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{t('settings.title')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-3xl px-5 pt-8 pb-12 sm:px-8">
	<h1 class="font-display text-3xl font-semibold">{t('settings.title')}</h1>

	<section class="mt-8 grid gap-8 sm:grid-cols-2">
		<div>
			<label for="locale" class="label">{t('settings.language')}</label>
			<select id="locale" class="field" value={i18n.locale} onchange={(e) => chooseLocale(e.currentTarget.value as Locale)}>
				<option value="id">Bahasa Indonesia</option>
				<option value="en">English</option>
			</select>
		</div>
		<fieldset>
			<legend class="label">{t('settings.theme')}</legend>
			<div class="grid grid-cols-3 border border-line-strong">
				{#each themes as theme (theme.value)}
					<label
						class="flex min-h-11 items-center justify-center text-sm has-checked:bg-surface-3 has-checked:font-semibold has-focus-visible:outline-2 has-focus-visible:outline-accent"
					>
						<input
							type="radio"
							name="theme"
							value={theme.value}
							checked={settings.theme === theme.value}
							onchange={() => settings.setTheme(theme.value)}
							class="sr-only"
						/>
						{#if settings.theme === theme.value}<span class="diamond mr-2" aria-hidden="true"></span>{/if}{t(theme.label)}
					</label>
				{/each}
			</div>
		</fieldset>
	</section>

	<section id="karakter" class="mt-10" aria-labelledby="character-heading">
		<h2 id="character-heading" class="section-title">{t('character.title')}</h2>
		<p class="hint mb-3">{t('character.hint')}</p>
		<div class="divide-y divide-line border-y border-line">
			<div class="flex min-h-16 flex-wrap items-center gap-3 py-2">
				{#if character}
					<img
						src={character.thumb}
						alt=""
						width="48"
						height="48"
						loading="lazy"
						class="chamfer chamfer-sm size-12 shrink-0 object-cover"
						style="object-position: {character.focus.x * 100}% {character.focus.y * 100}%"
					/>
				{/if}
				<div class="min-w-0 flex-1">
					<p class="font-semibold">{character?.name ?? t('character.none')}</p>
					{#if character?.concept}<p class="text-sm text-dim">{t(character.concept)}</p>{/if}
					<CharacterCredit scene={character} />
				</div>
				<button type="button" class="btn" aria-haspopup="dialog" onclick={() => (characterPickerOpen = true)}>
					{t('character.change')}
				</button>
			</div>
			<Switch
				checked={settings.sceneMotion}
				label={t('character.effects')}
				hint={t('character.effectsHint')}
				onChange={(on) => settings.setSceneMotion(on)}
			/>
		</div>
	</section>

	<section class="mt-10">
		<h2 class="section-title mb-2">{t('settings.playback')}</h2>
		<div class="divide-y divide-line border-y border-line">
			{#if !isTauri}
				<div class="max-w-xl py-3"><PlayerMode /></div>
			{/if}
			{#if !ui.videoInNowPlayingOnly && (isTauri || settings.playerMode === 'video')}
				<Switch
					checked={settings.musicFocus}
					label={t('settings.musicFocus')}
					hint={t('settings.musicFocusHint')}
					onChange={(on) => settings.setMusicFocus(on)}
				/>
			{/if}
			<Switch
				checked={settings.autoplay}
				label={t('settings.autoplay')}
				hint={t('settings.autoplayHint')}
				onChange={(on) => settings.setAutoplay(on)}
			/>
			<Switch
				checked={settings.skipSegments}
				label={t('settings.skipSegments')}
				hint={t('settings.skipSegmentsHint')}
				onChange={(on) => settings.setSkipSegments(on)}
			/>
			<Switch
				checked={settings.shortcuts}
				label={t('shortcuts.enable')}
				hint={t('shortcuts.enableHint')}
				onChange={(on) => settings.setShortcuts(on)}
			/>
		</div>
		<button type="button" class="btn mt-3" onclick={() => (ui.shortcutsOpen = true)}>
			<Icon name="keyboard" size={18} />{t('shortcuts.title')}
		</button>
	</section>

	{#await hasAccounts then available}
		{#if available}
			<section class="mt-10">
				<fieldset>
					<legend class="section-title mb-2">{t('settings.nadaQuality')}</legend>
					<div class="divide-y divide-line border-y border-line">
						{#each qualities as quality (quality.value)}
							<label class="flex min-h-16 items-center gap-4 px-2 hover:bg-surface">
								<input
									type="radio"
									name="quality"
									value={quality.value}
									checked={settings.quality === quality.value}
									onchange={() => settings.setQuality(quality.value)}
									class="h-4 w-4 accent-[var(--accent)]"
								/>
								<span>
									<span class="block font-medium">{t(quality.label)}</span>
									<span class="block text-sm text-dim">{t(quality.hint)}</span>
								</span>
							</label>
						{/each}
					</div>
				</fieldset>
			</section>
		{/if}
	{/await}

	{#if auth.signedIn}
		<!-- Di ponsel Studio dan Moderasi tidak muat di navigasi bawah, jadi pintasannya di sini. -->
		<section class="mt-10 md:hidden">
			<ul class="divide-y divide-line border-y border-line">
				<li>
					<a href={resolve('/(app)/studio')} class="flex min-h-14 items-center gap-3 px-2">
						<Icon name="mic" class="text-dim" /><span class="flex-1">{t('nav.artistStudio')}</span><Icon
							name="chevronRight"
							size={18}
							class="text-dim"
						/>
					</a>
				</li>
				{#if auth.isAdmin}
					<li>
						<a href={resolve('/(app)/moderasi')} class="flex min-h-14 items-center gap-3 px-2">
							<Icon name="shield" class="text-dim" /><span class="flex-1">{t('nav.moderation')}</span><Icon
								name="chevronRight"
								size={18}
								class="text-dim"
							/>
						</a>
					</li>
				{/if}
			</ul>
		</section>

		<section class="mt-10">
			<h2 class="section-title mb-2">{t('settings.devices')}</h2>
			{#if sync.devices.length}
				<ul class="divide-y divide-line border-y border-line">
					{#each sync.devices as device (device.deviceId)}
						<li class="flex min-h-12 items-center gap-3 px-2">
							<Icon name="devices" class="text-dim" />
							<span class="flex-1">{device.name}</span>
							{#if device.deviceId === sync.myDeviceId}<span class="text-sm text-dim">{t('settings.thisDevice')}</span>{/if}
						</li>
					{/each}
				</ul>
			{/if}
			{#if !sync.otherDevices.length}<p class="hint">{t('settings.noDevices')}</p>{/if}
		</section>

		<section class="mt-10">
			<h2 class="section-title mb-2">{t('settings.account')}</h2>
			<p class="text-dim">{t('settings.signedInAs', { email: auth.user?.email ?? '' })}</p>
			<div class="mt-4 flex flex-wrap gap-2">
				<button type="button" class="btn" onclick={signOut}><Icon name="logout" size={18} />{t('auth.signOut')}</button>
				<button type="button" class="btn" disabled={busy} onclick={exportData}>
					<Icon name="download" size={18} />{t('settings.exportData')}
				</button>
				<button type="button" class="btn btn-danger" onclick={() => ((password = ''), (deleteError = null), (deleting = true))}>
					<Icon name="trash" size={18} />{t('settings.deleteAccount')}
				</button>
			</div>
			<p class="hint">{t('settings.exportHint')}</p>
		</section>
	{:else}
		{#await hasAccounts then available}
			{#if available}
				<section class="mt-10">
					<p class="text-dim">{t('auth.signInPrompt')}</p>
					<a href={resolve('/(auth)/masuk')} class="btn mt-4">{t('auth.signInAction')}</a>
				</section>
			{/if}
		{/await}
	{/if}

	<p class="mt-12 text-xs text-dim">{t('settings.server')}: {API_BASE}</p>
</div>

<CharacterPicker bind:open={characterPickerOpen} />

<Dialog bind:open={deleting} title={t('settings.deleteTitle')}>
	<form id="delete-account" class="space-y-4" onsubmit={deleteAccount}>
		<p>{t('settings.deleteBody')}</p>
		{#if auth.user?.hasPassword}
			<div>
				<label for="delete-password" class="label">{t('settings.passwordConfirm')}</label>
				<input
					id="delete-password"
					type="password"
					class="field"
					bind:value={password}
					autocomplete="current-password"
					required
					aria-invalid={!!deleteError}
				/>
			</div>
		{/if}
		{#if deleteError}<p class="error-text" role="alert">{deleteError}</p>{/if}
	</form>
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" onclick={() => (deleting = false)}>{t('common.cancel')}</button>
		<button type="submit" form="delete-account" class="btn btn-danger" disabled={busy}>{t('settings.deleteConfirm')}</button>
	{/snippet}
</Dialog>
