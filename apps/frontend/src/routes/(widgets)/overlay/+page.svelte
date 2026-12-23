<script lang="ts">
	import RouletteStage from "#lib/components/widgets/RouletteStage.svelte";
	import { rouletteView } from "#lib/widgets/roulette-presentation";
	import { PublicRouletteStore } from "#lib/widgets/public-roulette-store.svelte";
	import { onDestroy } from "svelte";

	const roulette = new PublicRouletteStore();
	const view = $derived(rouletteView(roulette.state));

	onDestroy(() => roulette.stop());
	void roulette.start();
</script>

<svelte:head>
	<title>Оверлей — Рулетка</title>
</svelte:head>

<RouletteStage {view} rarities={roulette.rarities} />
