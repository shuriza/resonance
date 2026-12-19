<script lang="ts" generics="T extends string | number">
	// Pilihan tunggal yang pendek, semua terlihat sekaligus. Berlian menandai yang terpilih.
	let {
		label,
		options,
		value,
		hideLabel = false,
		onSelect
	}: {
		label: string;
		options: { value: T; label: string }[];
		value: T;
		hideLabel?: boolean;
		onSelect: (value: T) => void;
	} = $props();

	const name = `pilihan-${Math.random().toString(36).slice(2, 9)}`;
</script>

<fieldset>
	<legend class={hideLabel ? 'sr-only' : 'label'}>{label}</legend>
	<div class="grid auto-cols-fr grid-flow-col border border-line-strong">
		{#each options as option (option.value)}
			<label
				class="flex min-h-11 items-center justify-center gap-1.5 px-1 text-center text-sm hover:bg-surface-2 has-checked:bg-surface-3 has-checked:font-semibold has-focus-visible:outline-2 has-focus-visible:outline-accent"
			>
				<input
					type="radio"
					{name}
					value={option.value}
					checked={value === option.value}
					onchange={() => onSelect(option.value)}
					class="sr-only"
				/>
				{#if value === option.value}<span class="diamond max-sm:hidden" aria-hidden="true"></span>{/if}{option.label}
			</label>
		{/each}
	</div>
</fieldset>
