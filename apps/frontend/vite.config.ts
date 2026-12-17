import { execSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { defineConfig } from "vitest/config";
import { playwright } from "@vitest/browser-playwright";
import adapter from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";
import type { Plugin } from "vite";
import Icons from "unplugin-icons/vite";
import { parseArticle } from "./src/lib/articles/markdown.ts";

const backendTarget = process.env.VITE_BACKEND_URL ?? "http://localhost:3000";

const gitSha =
	process.env.VITE_BUILD_SHA ??
	(() => {
		try {
			return execSync("git rev-parse --short HEAD").toString().trim();
		} catch {
			return "unknown";
		}
	})();

function normalizeBase(input: string): string {
	if (!input) return "";
	let base = input;
	if (!base.startsWith("/")) base = `/${base}`;
	base = base.replace(/\/+$/, "");
	return base === "/" ? "" : base;
}

const ARTICLE_QUERY = "?article";

function articles(): Plugin {
	return {
		name: "sapa-articles",
		enforce: "pre",
		async load(id) {
			if (!id.endsWith(ARTICLE_QUERY)) return null;
			const source = await readFile(id.slice(0, -ARTICLE_QUERY.length), "utf8");
			return `export default ${JSON.stringify(parseArticle(source))};`;
		},
	};
}

export default defineConfig({
	define: {
		__GIT_SHA__: JSON.stringify(gitSha),
	},
	server: {
		proxy: {
			"/api": { target: backendTarget, changeOrigin: true },
			"/wapi": { target: backendTarget, changeOrigin: true, ws: true },
		},
	},
	plugins: [
		articles(),
		sveltekit({
			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes("node_modules") ? undefined : true,
				experimental: { async: true },
			},
			adapter: adapter(),
			paths: {
				base: normalizeBase(process.env.VITE_BASE_PATH ?? ""),
				relative: false,
			},
			experimental: { remoteFunctions: true },
		}),
		Icons({
			compiler: "svelte",
		}),
	],
	test: {
		expect: { requireAssertions: true },
		projects: [
			{
				extends: "./vite.config.ts",
				test: {
					name: "client",
					browser: {
						enabled: true,
						provider: playwright(),
						instances: [{ browser: "chromium", headless: true }],
					},
					include: ["src/**/*.svelte.{test,spec}.{js,ts}"],
					exclude: ["src/lib/server/**"],
				},
			},

			{
				extends: "./vite.config.ts",
				test: {
					name: "server",
					environment: "node",
					include: ["src/**/*.{test,spec}.{js,ts}"],
					exclude: ["src/**/*.svelte.{test,spec}.{js,ts}"],
				},
			},
		],
	},
});
