<script lang="ts">
	import RouletteStage from "#lib/components/widgets/RouletteStage.svelte";
	import { rouletteView } from "#lib/widgets/roulette-presentation";
	import { RouletteStore } from "#lib/widgets/roulette-store.svelte";
	import { onDestroy } from "svelte";

	const widgetAccessKey =
		typeof window !== "undefined"
			? (new URLSearchParams(window.location.search).get("widget_access_key") ??
				"")
			: "";

	const roulette = new RouletteStore(widgetAccessKey);
	const view = $derived(rouletteView(roulette.state));

	onDestroy(() => roulette.stop());
	roulette.start();
</script>

<svelte:head>
	<title>Виджет — Рулетка</title>
</svelte:head>

<RouletteStage {view} rarities={roulette.rarities} />
