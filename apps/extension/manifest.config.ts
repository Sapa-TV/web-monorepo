import packageJson from "./package.json" with { type: "json" };
import {
	DEFAULT_HOST_PERMISSION,
	TWITCH_HOST_PERMISSION,
} from "./src/config.ts";

export default {
	manifest_version: 3,
	name: "Sapa TV Extension",
	version: packageJson.version,
	description: "Twitch chat emotes from the Sapa TV catalog.",
	permissions: ["storage"],
	host_permissions: [TWITCH_HOST_PERMISSION, DEFAULT_HOST_PERMISSION],
	optional_host_permissions: ["https://*/*", "http://*/*"],
	background: {
		service_worker: "src/background/index.ts",
		type: "module",
	},
	content_scripts: [
		{
			matches: [TWITCH_HOST_PERMISSION],
			js: ["src/content/index.ts"],
			run_at: "document_idle",
		},
	],
	options_ui: {
		page: "src/options/index.html",
		open_in_tab: true,
	},
};
