<script lang="ts">
	import { resolve } from "$app/paths";
	import { Button, Card, Section } from "@sapa-tv-ru/ui-kit";
	import { onDestroy } from "svelte";
	import IconCheck from "~icons/lucide/check";
	import IconCopy from "~icons/lucide/copy";
	import { copyText } from "#lib/internal/clipboard";

	interface Props {
		accessKey: string;
	}

	let { accessKey }: Props = $props();

	type LinkTarget = "dock" | "widget" | "overlay";

	let copied = $state<LinkTarget | null>(null);

	let copyTimer: ReturnType<typeof setTimeout> | null = null;
	const COPY_FEEDBACK_MS = 1500;

	function linkFor(path: string, privateLink: boolean) {
		const base = `${location.origin}${resolve("").replace(/\/$/, "")}${path}`;
		return privateLink
			? `${base}?widget_access_key=${encodeURIComponent(accessKey)}`
			: base;
	}

	async function copyLink(
		target: LinkTarget,
		path: string,
		privateLink = true,
	) {
		if (!(await copyText(linkFor(path, privateLink)))) return;
		copied = target;
		if (copyTimer) clearTimeout(copyTimer);
		copyTimer = setTimeout(() => (copied = null), COPY_FEEDBACK_MS);
	}

	onDestroy(() => {
		if (copyTimer) clearTimeout(copyTimer);
	});
</script>

<Card>
	<Section
		title="Ссылки"
		hint="Ссылки с access key — для стримера; публичный оверлей открывается без ключа."
	>
		<div class="links-row">
			<Button
				size="sm"
				type="button"
				onclick={() => copyLink("dock", "/dock")}
				disabled={!accessKey}
				aria-label="Скопировать ссылку на док-панель"
			>
				{#if copied === "dock"}
					<IconCheck aria-hidden="true" />
				{:else}
					<IconCopy aria-hidden="true" />
				{/if}
				Док-панель
			</Button>
			<Button
				size="sm"
				type="button"
				onclick={() => copyLink("widget", "/roulette")}
				disabled={!accessKey}
				aria-label="Скопировать ссылку на виджет"
			>
				{#if copied === "widget"}
					<IconCheck aria-hidden="true" />
				{:else}
					<IconCopy aria-hidden="true" />
				{/if}
				Виджет
			</Button>
			<Button
				size="sm"
				type="button"
				onclick={() => copyLink("overlay", "/overlay", false)}
				aria-label="Скопировать публичную ссылку на оверлей"
			>
				{#if copied === "overlay"}
					<IconCheck aria-hidden="true" />
				{:else}
					<IconCopy aria-hidden="true" />
				{/if}
				Оверлей
			</Button>
		</div>
	</Section>
</Card>

<style>
	.links-row {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
</style>
