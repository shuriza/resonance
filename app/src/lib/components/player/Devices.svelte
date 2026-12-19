<script lang="ts">
	import Icon from '../Icon.svelte';
	import { t } from '#lib/i18n/index.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { sync } from '#lib/stores/sync.svelte.ts';

	let open = $state(false);
	let panel: HTMLDivElement | undefined = $state();
	let trigger: HTMLButtonElement | undefined = $state();

	const resumable = $derived(sync.resumable);

	function onKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			open = false;
			trigger?.focus();
		}
	}
</script>

<svelte:window
	onpointerdown={(e) => {
		if (open && !panel?.contains(e.target as Node) && !trigger?.contains(e.target as Node)) open = false;
	}}
/>

{#if auth.signedIn}
	<div class="relative">
		<button
			bind:this={trigger}
			type="button"
			class="icon-btn relative"
			aria-expanded={open}
			aria-controls="devices-panel"
			aria-label={t('player.devices')}
			onclick={() => (open = !open)}
		>
			<Icon name="devices" />
			{#if resumable}<span class="diamond absolute top-2 right-2 scale-75" aria-hidden="true"></span>{/if}
		</button>
		{#if open}
			<div
				bind:this={panel}
				id="devices-panel"
				role="dialog"
				aria-label={t('devices.title')}
				tabindex="-1"
				class="absolute right-0 bottom-full z-40 mb-2 w-80 border border-line-strong bg-surface-2 p-4 text-sm"
				onkeydown={onKeydown}
			>
				<p class="mb-3 font-display text-base font-semibold">{t('devices.title')}</p>
				{#if !sync.connected}
					<p class="mb-3 text-dim" role="status">{t('devices.offline')}</p>
				{/if}
				{#if resumable && resumable.current}
					<div class="mb-4 bg-surface-3 p-3">
						<p>{t('devices.playingOn', { device: sync.deviceLabel(resumable.deviceId), title: resumable.current.track.title })}</p>
						<div class="mt-2 flex flex-wrap gap-2">
							<button type="button" class="btn btn-primary min-h-10" onclick={() => (sync.continueHere(), (open = false))}>
								{t('devices.continueHere')}
							</button>
							{#if resumable.isPlaying}
								<button type="button" class="btn min-h-10" onclick={() => sync.command(resumable.deviceId, { type: 'pause' })}>
									{t('devices.pauseThere', { device: sync.deviceLabel(resumable.deviceId) })}
								</button>
							{/if}
						</div>
					</div>
				{/if}
				<ul class="space-y-1">
					{#each sync.devices as device (device.deviceId)}
						<li class="flex items-center gap-2 py-1">
							{#if device.deviceId === sync.myDeviceId}<span class="diamond" aria-hidden="true"></span>{:else}<span class="w-[7px]"
								></span>{/if}
							<span class="flex-1 truncate">{device.name}</span>
							{#if device.deviceId === sync.myDeviceId}<span class="text-dim">{t('devices.thisDevice')}</span>{/if}
						</li>
					{/each}
				</ul>
				{#if sync.otherDevices.length === 0}
					<p class="mt-3 text-dim">{t('devices.none')}</p>
				{/if}
			</div>
		{/if}
	</div>
{/if}
