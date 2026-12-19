<script lang="ts">
	import { resolve } from '$app/paths';
	import { ApiError, type Report } from '#lib/api/client.ts';
	import { moderationApi } from '#lib/api/endpoints.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import State from '#lib/components/State.svelte';
	import { formatDateTime } from '#lib/format.ts';
	import { errorText, t, type MessageKey } from '#lib/i18n/index.svelte.ts';
	import { Resource } from '#lib/resource.svelte.ts';
	import { auth } from '#lib/stores/auth.svelte.ts';
	import { toasts } from '#lib/stores/toast.svelte.ts';

	const reports = new Resource<Report[]>();
	let selected = $state<Report | null>(null);
	let action = $state<'dismiss' | 'takedown'>('dismiss');
	let note = $state('');
	let open = $state(false);
	let busy = $state(false);

	$effect(() => {
		if (auth.isAdmin) void reports.load(() => moderationApi.list());
	});

	function href(report: Report): string | null {
		if (!report.targetLabel) return null;
		if (report.targetType === 'album') return resolve('/(app)/album/[id]', { id: report.targetId });
		if (report.targetType === 'artist') return resolve('/(app)/artis/[id]', { id: report.targetId });
		if (report.targetType === 'playlist') return resolve('/(app)/playlist/[id]', { id: report.targetId });
		return null;
	}

	function choose(report: Report, next: 'dismiss' | 'takedown') {
		selected = report;
		action = next;
		note = '';
		open = true;
	}

	async function resolveReport() {
		if (!selected) return;
		const id = selected.id;
		busy = true;
		try {
			await moderationApi.resolve(id, action, note.trim() || undefined);
			reports.data = reports.data?.filter((r) => r.id !== id) ?? null;
			toasts.show(t('moderation.resolved'));
			open = false;
		} catch (err) {
			toasts.error(errorText(err instanceof ApiError ? err.code : null));
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{t('moderation.title')} · {t('app.name')}</title></svelte:head>

<div class="mx-auto max-w-5xl px-5 pt-8 pb-12 sm:px-8">
	<h1 class="font-display text-3xl font-semibold">{t('moderation.open')}</h1>
	{#if !auth.isAdmin}
		<State kind="error" message={t('errors.forbidden')} />
	{:else if reports.error}
		<State kind="error" message={reports.error} onRetry={reports.retry} />
	{:else if !reports.data}
		<State kind="loading" />
	{:else if !reports.data.length}
		<State kind="empty" icon="shield" message={t('moderation.empty')} />
	{:else}
		<ul class="mt-6 divide-y divide-line border-y border-line">
			{#each reports.data as report (report.id)}
				{@const link = href(report)}
				<li class="grid gap-4 py-5 md:grid-cols-[1fr_auto]">
					<div class="min-w-0">
						<p class="text-sm text-dim">
							{t(`report.${report.reason}` as MessageKey)}, {t(`common.${report.targetType}` as MessageKey).toLowerCase()}. {t(
								'moderation.received',
								{
									date: formatDateTime(report.createdAt)
								}
							)}
						</p>
						<h2 class="mt-1 text-lg font-semibold">
							{#if link}<a href={link} class="underline-offset-4 hover:underline">{report.targetLabel}</a>{:else}{report.targetLabel ??
									t('moderation.deletedTarget')}{/if}
						</h2>
						<p class="mt-2 max-w-prose whitespace-pre-line">{report.details}</p>
						{#if report.contactEmail}
							<p class="mt-2 text-sm text-dim">
								{t('moderation.reporter')}:
								<a href="mailto:{report.contactEmail}" class="text-text underline underline-offset-4">{report.contactEmail}</a>
							</p>
						{/if}
					</div>
					<div class="flex flex-wrap gap-2 md:flex-col md:items-stretch">
						<button type="button" class="btn btn-danger" onclick={() => choose(report, 'takedown')}>{t('moderation.takedown')}</button>
						<button type="button" class="btn" onclick={() => choose(report, 'dismiss')}>{t('moderation.dismiss')}</button>
					</div>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<Dialog bind:open title={action === 'takedown' ? t('moderation.takedown') : t('moderation.dismiss')}>
	<p class="font-semibold">{selected?.targetLabel ?? ''}</p>
	<div class="mt-4">
		<label for="note" class="label">{t('moderation.note')}</label>
		<textarea id="note" class="field min-h-24" bind:value={note} maxlength="2000"></textarea>
	</div>
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" onclick={() => (open = false)}>{t('common.cancel')}</button>
		<button type="button" class="btn {action === 'takedown' ? 'btn-danger' : 'btn-primary'}" disabled={busy} onclick={resolveReport}>
			{action === 'takedown' ? t('moderation.takedown') : t('moderation.dismiss')}
		</button>
	{/snippet}
</Dialog>
