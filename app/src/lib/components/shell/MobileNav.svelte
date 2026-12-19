<script lang="ts">
	import { page } from '$app/state';
	import Icon from '../Icon.svelte';
	import { browse, isActive, libraryItem, localItem, settingsItem } from './nav.ts';
	import { t } from '#lib/i18n/index.svelte.ts';

	const items = [...browse, libraryItem, ...(localItem ? [localItem] : []), settingsItem];
</script>

<nav aria-label={t('nav.main')} class="border-t border-line bg-surface pb-[env(safe-area-inset-bottom)] md:hidden">
	<ul class="flex">
		{#each items as item (item.href)}
			{@const active = isActive(item, page.url.pathname)}
			<li class="min-w-0 flex-1">
				<a
					href={item.href}
					aria-current={active ? 'page' : undefined}
					class="flex min-h-14 flex-col items-center justify-center gap-0.5 text-[0.7rem] {active ? 'font-semibold text-text' : 'text-dim'}"
				>
					<span class="relative">
						<Icon name={item.icon} />
						{#if active}<span class="diamond absolute -bottom-2 left-1/2 -translate-x-1/2 scale-75" aria-hidden="true"></span>{/if}
					</span>
					<span class="mt-1 max-w-full truncate px-0.5">{t(item.label)}</span>
				</a>
			</li>
		{/each}
	</ul>
</nav>
