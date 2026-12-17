import { DEFAULT_HOST_PERMISSION } from "./src/config.ts";

export default {
	manifest_version: 3,
	name: "Sapa TV Extension",
	version: "0.1.0",
	description: "Twitch chat emotes from the Sapa TV catalog.",
	permissions: ["storage"],
	host_permissions: ["https://www.twitch.tv/*", DEFAULT_HOST_PERMISSION],
	optional_host_permissions: ["https://*/*", "http://*/*"],
	background: {
		service_worker: "src/background/index.ts",
		type: "module",
	},
	content_scripts: [
		{
			matches: ["https://www.twitch.tv/*"],
			js: ["src/content/index.ts"],
			run_at: "document_idle",
		},
	],
	options_ui: {
		page: "src/options/index.html",
		open_in_tab: true,
	},
};
