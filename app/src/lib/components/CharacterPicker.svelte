<script lang="ts">
	import { untrack } from 'svelte';
	import Backdrop from './Backdrop.svelte';
	import CharacterCredit from './CharacterCredit.svelte';
	import CharacterDialog from './CharacterDialog.svelte';
	import Dialog from './Dialog.svelte';
	import Icon from './Icon.svelte';
	import Menu from './Menu.svelte';
	import Segmented from './Segmented.svelte';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { characters, sceneFor, type Character, type ScenePlace } from '#lib/stores/characters.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { accentPair } from '#lib/theme/color.ts';

	let { open = $bindable(false) }: { open?: boolean } = $props();

	let draftId = $state<string | null | undefined>(undefined);
	let place = $state<ScenePlace>('home');
	let palette = $state<'dark' | 'light'>('dark');
	let editorOpen = $state(false);
	let editing = $state<Character | null>(null);
	let choiceList = $state<HTMLDivElement>();

	const activeId = $derived(characters.active?.id ?? null);
	const selectedId = $derived(draftId === undefined ? activeId : draftId);
	const selected = $derived(characters.list.find(({ id }) => id === selectedId) ?? null);
	const scene = $derived(sceneFor(selected, place));
	const tones = $derived(selected ? accentPair(selected.accent)[palette] : undefined);
	const sceneOptions = $derived([
		{ value: 'home' as const, label: t('nav.home') },
		{ value: 'playing' as const, label: t('player.nowPlaying') }
	]);
	const palettes = $derived([
		{ value: 'dark' as const, label: t('settings.themeDark') },
		{ value: 'light' as const, label: t('settings.themeLight') }
	]);

	$effect(() => {
		if (!open) return;
		draftId = undefined;
		place = 'home';
		palette = untrack(() => settings.resolvedTheme);
	});

	$effect(() => {
		const list = choiceList;
		if (!list) return;
		const frame = requestAnimationFrame(() => {
			const checked = list.querySelector<HTMLInputElement>('input:checked')?.parentElement;
			if (!checked) return;
			const choice = checked.getBoundingClientRect();
			const container = list.getBoundingClientRect();
			list.scrollTo({ left: choice.left - container.left, top: choice.top - container.top });
		});
		return () => cancelAnimationFrame(frame);
	});

	function edit(character: Character | null) {
		editing = character;
		editorOpen = true;
	}

	async function remove(character: Character) {
		await characters.remove(character.id);
		if (draftId === character.id) draftId = undefined;
		toasts.show(t('character.removed', { name: character.name }));
	}

	function apply() {
		try {
			characters.select(selected?.id ?? null);
		} catch {
			toasts.error(errorText('storage_full'));
			return;
		}
		toasts.show(t('character.applied', { name: selected?.name ?? t('character.none') }));
		open = false;
	}
</script>

{#snippet choice(character: Character | null)}
	{@const id = character?.id ?? null}
	<label class="theme-choice relative flex min-w-0 cursor-pointer gap-2.5 px-2 py-2">
		<input type="radio" name="theme-choice" class="sr-only" checked={selectedId === id} onchange={() => (draftId = id)} />
		<span class="chamfer chamfer-sm grid aspect-square size-12 shrink-0 place-items-center overflow-hidden bg-surface-2">
			{#if character}
				<img
					src={character.thumb}
					alt=""
					width="48"
					height="48"
					loading="lazy"
					decoding="async"
					class="h-full w-full object-cover"
					style="object-position: {character.focus.x * 100}% {character.focus.y * 100}%"
				/>
			{:else}
				<Icon name="image" size={20} class="text-dim" />
			{/if}
		</span>
		<span class="grid min-w-0 flex-1 content-center gap-0.5 leading-tight">
			<span class="block text-sm font-semibold break-words text-text">{character?.name ?? t('character.none')}</span>
			{#if character?.concept}
				<span class="block text-xs text-dim">{t(character.concept)}</span>
			{/if}
			{#if activeId === id}
				<span class="flex items-center gap-1.5 text-xs text-dim">
					<Icon name="check" size={12} class="shrink-0 text-accent" />{t('character.active')}
				</span>
			{/if}
		</span>
	</label>
{/snippet}

<Dialog bind:open title={t('character.change')} wide scrollBody>
	{#if open}
		<div class="grid min-w-0 gap-4 sm:grid-cols-[minmax(0,1fr)_minmax(10.75rem,0.48fr)] sm:items-start">
			<div class="min-w-0 space-y-3">
				<div class="grid min-w-0 grid-cols-1 gap-2 min-[380px]:grid-cols-[minmax(0,1.45fr)_minmax(0,1fr)]">
					<Segmented
						label={t('character.previewScene')}
						options={sceneOptions}
						value={place}
						onSelect={(next) => (place = next)}
						hideLabel
					/>
					<Segmented
						label={t('character.previewColors')}
						options={palettes}
						value={palette}
						onSelect={(next) => (palette = next)}
						hideLabel
					/>
				</div>

				<div
					class="relative isolate flex aspect-[8/5] min-h-36 items-end overflow-hidden border border-line bg-bg p-4 text-text sm:p-5"
					data-theme={palette}
					data-scene-preview={place}
					style:--accent={tones?.accent}
					style:--on-accent={tones?.onAccent}
				>
					<Backdrop {scene} mode="utama" preview />
					<div class="min-w-0">
						<span aria-hidden="true" class="mb-2 block h-0.5 w-9 bg-accent"></span>
						<p class="font-display text-xl leading-tight font-semibold break-words sm:text-2xl">{selected?.name ?? t('character.none')}</p>
						{#if selected?.concept}<p class="mt-1 text-xs text-dim sm:text-sm">{t(selected.concept)}</p>{/if}
					</div>
				</div>

				<div class="flex min-h-7 items-center">
					{#if scene?.credit}
						<CharacterCredit {scene} />
					{:else if selected?.referenceUrl}
						<a
							href={selected.referenceUrl}
							target="_blank"
							rel="noreferrer"
							class="inline-flex min-h-7 items-center gap-1 text-xs text-dim underline-offset-4 hover:text-text hover:underline"
						>
							<Icon name="external" size={13} />{t('character.referenceFor', { name: selected.name })}
						</a>
					{/if}
				</div>
			</div>

			<fieldset class="min-w-0 sm:border-l sm:border-line sm:pl-4">
				<legend class="sr-only">{t('character.chooseTheme')}</legend>
				<div
					bind:this={choiceList}
					class="choice-list flex min-w-0 gap-1 overflow-x-auto p-1 sm:max-h-[min(48dvh,21rem)] sm:flex-col sm:overflow-y-auto"
				>
					{#each characters.list as character (character.id)}
						<div class="flex w-40 shrink-0 border border-line sm:w-auto">
							<div class="min-w-0 flex-1">{@render choice(character)}</div>
							{#if character.own}
								<div class="self-center">
									<Menu
										label={t('character.actionsFor', { name: character.name })}
										items={() => [
											{ label: t('character.edit'), icon: 'settings', onSelect: () => edit(character) },
											{ label: t('character.remove'), icon: 'trash', danger: true, onSelect: () => void remove(character) }
										]}
									/>
								</div>
							{/if}
						</div>
					{/each}
					<div class="min-w-32 shrink-0 border border-line sm:min-w-0">{@render choice(null)}</div>
				</div>
			</fieldset>
		</div>
	{/if}

	{#snippet footer()}
		<button type="button" class="btn btn-quiet mr-auto px-2 sm:px-3" aria-label={t('character.add')} onclick={() => edit(null)}>
			<Icon name="plus" size={18} /><span class="hidden sm:inline">{t('character.add')}</span>
		</button>
		<button type="button" class="btn btn-quiet px-3" onclick={() => (open = false)}>{t('common.cancel')}</button>
		<button type="button" class="btn btn-primary px-4" disabled={selectedId === activeId} onclick={apply}>{t('character.apply')}</button>
	{/snippet}
</Dialog>

<CharacterDialog
	bind:open={editorOpen}
	{editing}
	onSaved={(id) => {
		draftId = id;
		place = 'home';
	}}
/>

<style>
	.theme-choice {
		min-height: 4rem;
	}
	.theme-choice:hover,
	.theme-choice:has(:checked) {
		background: var(--surface-2);
	}
	.theme-choice:has(:checked) {
		box-shadow: inset 2px 0 var(--accent);
	}
	.theme-choice:has(:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.choice-list {
		scrollbar-width: thin;
		scroll-snap-type: x proximity;
	}
	.choice-list > * {
		scroll-snap-align: start;
	}
	@media (min-width: 640px) {
		.choice-list {
			scroll-snap-type: y proximity;
		}
	}
</style>
