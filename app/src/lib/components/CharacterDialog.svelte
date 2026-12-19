<script lang="ts">
	import Dialog from './Dialog.svelte';
	import Icon from './Icon.svelte';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { characters, type Character } from '#lib/stores/characters.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { ImageError, prepareImage, type PreparedImage } from '#lib/theme/image.ts';

	// Satu formulir untuk menambah karakter dan mengatur karakter yang sudah ada.
	let {
		open = $bindable(false),
		editing = null,
		onSaved
	}: { open?: boolean; editing?: Character | null; onSaved: (id: string) => void } = $props();

	let name = $state('');
	let credit = $state('');
	let accent = $state('#8fa3c8');
	let focusX = $state(50);
	let focusY = $state(25);
	let prepared = $state.raw<PreparedImage | null>(null);
	let preview = $state<string | null>(null);
	let fileName = $state<string | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);

	$effect(() => {
		if (!open) return;
		name = editing?.name ?? '';
		credit = editing?.credit ?? '';
		accent = editing?.accent ?? '#8fa3c8';
		focusX = Math.round((editing?.focus.x ?? 0.5) * 100);
		focusY = Math.round((editing?.focus.y ?? 0.25) * 100);
		prepared = null;
		preview = editing?.image ?? null;
		fileName = null;
		error = null;
	});

	$effect(() => {
		if (!prepared) return;
		const url = URL.createObjectURL(prepared.image);
		preview = url;
		return () => URL.revokeObjectURL(url);
	});

	async function choose(event: Event & { currentTarget: HTMLInputElement }) {
		const file = event.currentTarget.files?.[0];
		if (!file) return;
		busy = true;
		error = null;
		try {
			prepared = await prepareImage(file);
			accent = prepared.accent;
			fileName = file.name;
			if (!name)
				name = file.name
					.replace(/\.[^.]+$/, '')
					.replace(/[._-]+/g, ' ')
					.trim()
					.slice(0, 40);
		} catch (err) {
			error = errorText(err instanceof ImageError ? err.code : null);
		} finally {
			busy = false;
		}
	}

	/** Klik di pratinjau menaruh titik fokus; penggeser di bawahnya untuk keyboard. */
	function pickFocus(event: MouseEvent & { currentTarget: HTMLElement }) {
		const box = event.currentTarget.getBoundingClientRect();
		focusX = Math.round(((event.clientX - box.left) / box.width) * 100);
		focusY = Math.round(((event.clientY - box.top) / box.height) * 100);
	}

	async function save(event: SubmitEvent) {
		event.preventDefault();
		const details = { name: name.trim(), credit: credit.trim() || undefined, accent, focus: { x: focusX / 100, y: focusY / 100 } };
		if (!details.name || busy || (!editing && !prepared)) return;
		busy = true;
		error = null;
		try {
			if (editing) {
				await characters.update(editing.id, details);
				onSaved(editing.id);
			} else if (prepared) {
				onSaved(await characters.add(details, prepared));
			}
			toasts.show(t('character.added', { name: details.name }));
			open = false;
		} catch (err) {
			error = errorText(err instanceof ImageError ? err.code : null);
		} finally {
			busy = false;
		}
	}
</script>

<Dialog bind:open title={editing ? t('character.edit') : t('character.add')} wide>
	<form id="character-form" class="grid gap-5 sm:grid-cols-2" onsubmit={save}>
		<div class="space-y-4">
			{#if !editing}
				<div class="berkas">
					<span class="label" id="character-image-label">{t('character.image')}</span>
					<input
						id="character-image"
						type="file"
						accept="image/jpeg,image/png,image/webp"
						class="sr-only"
						aria-labelledby="character-image-label"
						aria-describedby="character-image-hint"
						onchange={choose}
					/>
					<label for="character-image" class="btn w-full justify-start">
						<Icon name="image" size={18} class="flex-none" /><span class="truncate">
							{busy ? t('character.preparing') : (fileName ?? t('character.chooseImage'))}
						</span>
					</label>
					<p id="character-image-hint" class="hint">{t('character.imageHint')}</p>
				</div>
			{/if}
			<div>
				<label for="character-name" class="label">{t('character.name')}</label>
				<input id="character-name" class="field" bind:value={name} maxlength="40" required autocomplete="off" />
			</div>
			<div>
				<label for="character-credit" class="label">{t('character.credit')}</label>
				<input id="character-credit" class="field" bind:value={credit} maxlength="80" autocomplete="off" />
			</div>
			<div>
				<label for="character-accent" class="label">{t('character.accent')}</label>
				<input
					id="character-accent"
					type="color"
					class="h-11 w-full border border-line-strong bg-surface-2 p-1"
					bind:value={accent}
					aria-describedby="character-accent-hint"
				/>
				<p id="character-accent-hint" class="hint">{t('character.accentHint')}</p>
			</div>
		</div>
		<div class="space-y-4">
			{#if preview}
				<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
				<div class="relative mx-auto w-fit cursor-crosshair overflow-hidden bg-surface-2" onclick={pickFocus}>
					<img src={preview} alt="" class="block max-h-80 max-w-full" />
					<span class="fokus" style="left: {focusX}%; top: {focusY}%" aria-hidden="true"></span>
				</div>
				<div>
					<label for="character-focus-x" class="label">{t('character.focusX')}</label>
					<input id="character-focus-x" type="range" min="0" max="100" class="range" bind:value={focusX} style="--fill: {focusX}%" />
				</div>
				<div>
					<label for="character-focus-y" class="label">{t('character.focusY')}</label>
					<input id="character-focus-y" type="range" min="0" max="100" class="range" bind:value={focusY} style="--fill: {focusY}%" />
				</div>
			{:else}
				<div class="grid h-full min-h-40 place-items-center border border-dashed border-line-strong text-dim">
					<Icon name="image" size={32} />
				</div>
			{/if}
		</div>
		{#if error}<p class="error-text sm:col-span-2" role="alert">{error}</p>{/if}
	</form>
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" onclick={() => (open = false)}>{t('common.cancel')}</button>
		<button type="submit" form="character-form" class="btn btn-primary" disabled={busy || !name.trim() || (!editing && !prepared)}>
			{t('common.save')}
		</button>
	{/snippet}
</Dialog>

<style>
	.berkas:has(input:focus-visible) .btn {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	/* Penanda berlian dengan tepi gelap dan terang, supaya terlihat di atas gambar apa pun. */
	.fokus {
		position: absolute;
		width: 16px;
		height: 16px;
		border: 2px solid #fff;
		outline: 2px solid #0b0e14;
		transform: translate(-50%, -50%) rotate(45deg);
		pointer-events: none;
	}
</style>
