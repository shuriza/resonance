<script lang="ts">
	let {
		checked,
		label,
		hint,
		onChange
	}: { checked: boolean; label: string; hint?: string; onChange: (checked: boolean) => void } = $props();
</script>

<button
	type="button"
	role="switch"
	aria-checked={checked}
	class="flex min-h-12 w-full items-center justify-between gap-4 py-1.5 text-left"
	onclick={() => onChange(!checked)}
>
	<span class="min-w-0">
		<span class="block font-medium">{label}</span>
		{#if hint}<span class="block text-sm text-dim">{hint}</span>{/if}
	</span>
	<span class="rel" class:nyala={checked} aria-hidden="true"><span></span></span>
</button>

<style>
	/* Sakelar bersudut: kotaknya berlian, jadi nyala dan mati berbeda letak, bentuk isian, dan warna. */
	.rel {
		position: relative;
		flex: none;
		width: 44px;
		height: 24px;
		border: 1px solid var(--line-strong);
		background: var(--surface-2);
		border-radius: 4px;
	}
	.rel > span {
		position: absolute;
		top: 6px;
		left: 7px;
		width: 10px;
		height: 10px;
		border: 2px solid var(--line-strong);
		transform: rotate(45deg);
		transition: left 120ms;
	}
	.rel.nyala {
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 22%, var(--surface-2));
	}
	.rel.nyala > span {
		left: 25px;
		border-color: var(--accent);
		background: var(--accent);
	}
</style>
