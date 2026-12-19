<script lang="ts">
	import phoenix from '#lib/assets/nada-phoenix.png';
	import { t } from '#lib/i18n/index.svelte.ts';

	let { compact = false }: { compact?: boolean } = $props();
</script>

<span class="inline-flex items-center gap-2.5 font-display text-xl font-bold tracking-wide">
	<span class="chamfer size-10 flex-none overflow-hidden bg-black" style="--c: 7px">
		<img src={phoenix} alt="" width="40" height="40" class="scale-[1.28]" />
	</span>
	<span class={compact ? 'sr-only lg:not-sr-only' : undefined}>{t('app.name')}</span>
</span>
