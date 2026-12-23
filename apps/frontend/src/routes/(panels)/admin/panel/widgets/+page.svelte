<script lang="ts">
	import { api } from "#lib/api";
	import { Alert } from "@sapa-tv-ru/ui-kit";
	import AccessKeyCard from "#lib/components/admin/widgets/AccessKeyCard.svelte";
	import PresenceCard from "#lib/components/admin/widgets/PresenceCard.svelte";
	import WidgetLinksCard from "#lib/components/admin/widgets/WidgetLinksCard.svelte";
	import { onMount } from "svelte";
	import { normalizeApiError } from "#lib/internal/api-error";
	import { describeApiError } from "#lib/api-error-text";

	let accessKey = $state("");
	let loaded = $state(false);
	let error = $state("");

	function setError(err: unknown) {
		error = describeApiError(normalizeApiError(err));
	}

	async function loadWak() {
		const res = await api.getWidgetAccessKey();
		if (res.isErr()) {
			setError(res.error);
			return;
		}
		accessKey = res.value.widget_access_key;
	}

	onMount(() => {
		void loadWak().finally(() => (loaded = true));
	});
</script>

<svelte:head>
	<title>Sapa TV | Виджеты</title>
</svelte:head>

{#if error}
	<Alert tone="error">{error}</Alert>
{/if}

{#if loaded}
	<PresenceCard />
	<AccessKeyCard {accessKey} onrotated={loadWak} />
	<WidgetLinksCard {accessKey} />
{/if}
