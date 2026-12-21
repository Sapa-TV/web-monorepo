<script lang="ts">
	import { asset } from "$app/paths";
	import { api } from "#lib/api";
	import PlatformCredentialsCard from "#lib/components/admin/platforms/PlatformCredentialsCard.svelte";
	import IconTwitch from "~icons/lucide/twitch";

	async function startTwitchAuth() {
		return api.startTwitchAuth();
	}

	async function startVkVideoLiveAuth() {
		return api.startVkVideoLiveAuth();
	}
</script>

<svelte:head>
	<title>Sapa TV | Платформы</title>
</svelte:head>

<PlatformCredentialsCard
	platform="twitch"
	title="Twitch"
	description="Учётка, от имени которой бекенд ходит в Twitch (стрим-статус, чтение чата)."
	buttonVariant="twitch"
	startAuth={startTwitchAuth}
>
	{#snippet icon()}
		<IconTwitch aria-hidden="true" />
	{/snippet}
</PlatformCredentialsCard>

<PlatformCredentialsCard
	platform="vk_video_live"
	title="VK Видео Live"
	description="Учётка, от имени которой бекенд читает чат канала и пишет в него."
	startAuth={startVkVideoLiveAuth}
>
	{#snippet icon()}
		<img
			src={asset("icons/vk-video-live-sign-logo.svg")}
			alt=""
			aria-hidden="true"
			class="vk-video-live-logo"
		/>
	{/snippet}
</PlatformCredentialsCard>

<style>
	.vk-video-live-logo {
		display: block;
		width: 1em;
		height: 1em;
		flex-shrink: 0;
	}
</style>
