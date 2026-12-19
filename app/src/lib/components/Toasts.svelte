<script lang="ts">
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { t } from '#lib/i18n/index.svelte.ts';
	import Icon from './Icon.svelte';
</script>

<div
	class="pointer-events-none fixed inset-x-0 bottom-36 z-50 flex flex-col items-center gap-2 px-4 md:bottom-28"
	aria-live="polite"
	role="status"
>
	{#each toasts.items as toast (toast.id)}
		<div class="pointer-events-auto flex max-w-md items-center gap-3 border border-line-strong bg-surface-2 py-2 pr-2 pl-4 text-sm">
			{#if toast.kind === 'error'}
				<Icon name="alert" size={18} class="text-danger" />
			{/if}
			<p class="flex-1">{toast.message}</p>
			{#if toast.action}
				<button
					type="button"
					class="btn btn-quiet min-h-9 px-3 text-accent"
					onclick={() => {
						toast.action?.run();
						toasts.dismiss(toast.id);
					}}
				>
					{toast.action.label}
				</button>
			{/if}
			<button type="button" class="icon-btn h-9 w-9" aria-label={t('common.close')} onclick={() => toasts.dismiss(toast.id)}>
				<Icon name="close" size={16} />
			</button>
		</div>
	{/each}
</div>
