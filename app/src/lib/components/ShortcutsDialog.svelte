<script lang="ts">
	import Dialog from './Dialog.svelte';
	import Switch from './Switch.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { shortcuts } from '#lib/shortcuts.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';
</script>

<Dialog bind:open={ui.shortcutsOpen} title={t('shortcuts.title')}>
	<dl class="divide-y divide-line">
		{#each shortcuts as shortcut (shortcut.label)}
			<div class="flex items-center justify-between gap-4 py-2">
				<dt>{t(shortcut.label)}</dt>
				<dd class="flex flex-none gap-1.5">
					{#each shortcut.shown as key (key)}
						<kbd class="border border-line-strong bg-surface-2 px-2 py-0.5 font-display text-sm">
							{key === 'spasi' ? t('shortcuts.space') : key}
						</kbd>
					{/each}
				</dd>
			</div>
		{/each}
	</dl>
	<div class="mt-4 border-t border-line pt-3">
		<Switch
			checked={settings.shortcuts}
			label={t('shortcuts.enable')}
			hint={t('shortcuts.enableHint')}
			onChange={(on) => settings.setShortcuts(on)}
		/>
	</div>
</Dialog>
