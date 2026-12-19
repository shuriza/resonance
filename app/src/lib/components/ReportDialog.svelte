<script lang="ts">
	import Dialog from './Dialog.svelte';
	import { ApiError } from '#lib/api/client.ts';
	import { moderationApi } from '#lib/api/endpoints.ts';
	import { errorText, t } from '#lib/i18n/index.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';
	import { ui } from '#lib/stores/ui.svelte.ts';

	const reasons = ['copyright', 'explicit_unlabeled', 'abuse', 'other'] as const;

	let open = $state(false);
	let reason = $state<(typeof reasons)[number]>('copyright');
	let details = $state('');
	let contact = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);
	const target = $derived(ui.report);

	$effect(() => {
		if (ui.report) {
			open = true;
			error = null;
			details = '';
		}
	});
	$effect(() => {
		if (!open) ui.report = null;
	});

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!target) return;
		busy = true;
		error = null;
		try {
			await moderationApi.report({
				targetType: target.type,
				targetId: target.id,
				reason,
				details: details.trim(),
				contactEmail: contact.trim() || undefined
			});
			toasts.show(t('report.sent'));
			open = false;
		} catch (err) {
			error = errorText(err instanceof ApiError ? err.code : null);
		} finally {
			busy = false;
		}
	}
</script>

<Dialog bind:open title={t('report.title', { target: target?.label ?? '' })}>
	<form id="report-form" class="space-y-4" onsubmit={submit}>
		<fieldset>
			<legend class="label">{t('report.reason')}</legend>
			<div class="space-y-1">
				{#each reasons as value (value)}
					<label class="flex min-h-11 items-center gap-3">
						<input type="radio" name="reason" {value} bind:group={reason} class="h-4 w-4 accent-[var(--accent)]" />
						{t(`report.${value}`)}
					</label>
				{/each}
			</div>
		</fieldset>
		<div>
			<label for="report-details" class="label">{t('report.details')}</label>
			<textarea id="report-details" class="field min-h-28" bind:value={details} maxlength="4000" required aria-describedby="report-hint"
			></textarea>
			<p id="report-hint" class="hint">{t('report.detailsHint')}</p>
		</div>
		{#if !auth.signedIn}
			<div>
				<label for="report-contact" class="label">{t('report.contact')}</label>
				<input id="report-contact" type="email" class="field" bind:value={contact} required autocomplete="email" />
			</div>
		{/if}
		{#if error}<p class="error-text" role="alert">{error}</p>{/if}
	</form>
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" onclick={() => (open = false)}>{t('common.cancel')}</button>
		<button type="submit" form="report-form" class="btn btn-primary" disabled={busy || !details.trim()}>{t('report.submit')}</button>
	{/snippet}
</Dialog>
