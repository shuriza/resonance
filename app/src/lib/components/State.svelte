<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon, { type IconName } from './Icon.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';

	// Satu komponen untuk tiga keadaan data: kosong, memuat, galat. Setiap keadaan menyebut sebabnya
	// dan, bila ada, satu aksi yang bisa dilakukan.
	let {
		kind,
		message,
		icon,
		onRetry,
		children
	}: {
		kind: 'empty' | 'loading' | 'error';
		message?: string;
		icon?: IconName;
		onRetry?: () => void;
		children?: Snippet;
	} = $props();
</script>

<div
	class="flex flex-col items-start gap-3 py-8"
	role={kind === 'error' ? 'alert' : 'status'}
	aria-busy={kind === 'loading' ? 'true' : undefined}
>
	{#if kind === 'loading'}
		<div class="flex items-center gap-3 text-dim">
			<span class="loader" aria-hidden="true"></span>
			<span>{message ?? t('common.loading')}</span>
		</div>
	{:else}
		<div class="flex items-start gap-3 {kind === 'error' ? 'text-danger' : 'text-dim'}">
			<Icon name={icon ?? (kind === 'error' ? 'alert' : 'note')} size={20} class="mt-0.5 flex-none" />
			<p class="max-w-prose {kind === 'error' ? 'text-text' : ''}">{message}</p>
		</div>
		{#if kind === 'error' && onRetry}
			<button type="button" class="btn ml-8" onclick={onRetry}><Icon name="refresh" size={18} />{t('errors.retry')}</button>
		{/if}
		{#if children}
			<div class="ml-8">{@render children()}</div>
		{/if}
	{/if}
</div>

<style>
	.loader {
		width: 14px;
		height: 14px;
		border: 2px solid var(--line-strong);
		border-top-color: var(--accent);
		transform: rotate(45deg);
		animation: spin 0.8s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(405deg);
		}
	}
</style>
