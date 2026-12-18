import { execFileSync, spawn } from "node:child_process";
import {
	cpSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const extensionRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(extensionRoot, "../..");
const distDir = join(extensionRoot, "dist");
const sleep = (ms) =>
	new Promise((resolvePromise) => setTimeout(resolvePromise, ms));

function findChrome() {
	if (process.env.CHROME_PATH) {
		if (!existsSync(process.env.CHROME_PATH)) {
			throw new Error(`CHROME_PATH does not exist: ${process.env.CHROME_PATH}`);
		}
		return process.env.CHROME_PATH;
	}
	const bundled = chromium.executablePath();
	if (existsSync(bundled)) {
		return bundled;
	}
	throw new Error(
		"Run `pnpm --filter extension exec playwright-core install chromium` or set CHROME_PATH to a Chromium build that supports --load-extension.",
	);
}

function reservePort() {
	return new Promise((resolvePort, reject) => {
		const server = createServer();
		server.once("error", reject);
		server.listen(0, "127.0.0.1", () => {
			const address = server.address();
			if (address === null || typeof address === "string") {
				server.close();
				reject(new Error("Failed to reserve a local port."));
				return;
			}
			const { port } = address;
			server.close((error) => {
				if (error) reject(error);
				else resolvePort(port);
			});
		});
	});
}

function createCatalogFixture(directory) {
	mkdirSync(join(directory, "emotes"), { recursive: true });
	writeFileSync(
		join(directory, "manifest.json"),
		JSON.stringify({
			version: "browser-smoke",
			emotes: [
				{
					code: "Smoke",
					path: "emotes/smoke.svg",
					format: "svg",
					animated: false,
					source: "browser-smoke",
				},
			],
		}),
	);
	writeFileSync(
		join(directory, "emotes", "smoke.svg"),
		'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><rect width="8" height="8"/></svg>',
	);
}

function copyExtensionWithLocalHostPermission(targetDirectory, port) {
	cpSync(distDir, targetDirectory, { recursive: true });
	const manifestPath = join(targetDirectory, "manifest.json");
	const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
	const localOrigin = `http://127.0.0.1/*`;
	if (!manifest.host_permissions.includes(localOrigin)) {
		manifest.host_permissions.push(localOrigin);
	}
	writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
	const localCatalogUrl = `http://127.0.0.1:${port}/api/catalog/archive`;
	return { manifest, localCatalogUrl };
}

async function waitForHealth(port, backend, getLogs) {
	const deadline = Date.now() + 45_000;
	while (Date.now() < deadline) {
		if (backend.exitCode !== null) {
			throw new Error(
				`Backend exited with code ${backend.exitCode}.\n${getLogs()}`,
			);
		}
		try {
			const response = await fetch(`http://127.0.0.1:${port}/api/health`);
			if (response.ok) return;
		} catch {
			// The backend is still starting.
		}
		await sleep(250);
	}
	throw new Error(`Backend did not become healthy.\n${getLogs()}`);
}

function startBackend(port, databasePath, catalogDir, cwd) {
	const metadata = JSON.parse(
		execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
			cwd: repoRoot,
			encoding: "utf8",
		}),
	);
	const targetDir = metadata.target_directory;
	execFileSync("cargo", ["build", "-q", "-p", "backend"], {
		cwd: repoRoot,
		stdio: "inherit",
	});
	const binary = join(
		targetDir,
		"debug",
		process.platform === "win32" ? "backend.exe" : "backend",
	);
	const env = { ...process.env };
	delete env.CORS_ORIGINS;
	env.PORT = String(port);
	env.DATABASE_URL = `sqlite:${databasePath.replaceAll("\\", "/")}?mode=rwc`;
	env.CATALOG_DIR = catalogDir;
	// An empty value disables CORS even when a local .env defines CORS_ORIGINS.
	env.CORS_ORIGINS = "";
	env.COOKIE_SECURE = "false";
	const child = spawn(binary, [], {
		cwd,
		env,
		stdio: ["ignore", "pipe", "pipe"],
	});
	let logs = "";
	child.stdout.on("data", (chunk) => {
		logs += chunk.toString();
	});
	child.stderr.on("data", (chunk) => {
		logs += chunk.toString();
	});
	return { child, getLogs: () => logs };
}

async function stopBackend(child) {
	if (child.exitCode !== null || child.killed) return;
	const exited = new Promise((resolveExit) => child.once("exit", resolveExit));
	child.kill();
	await Promise.race([exited, sleep(5_000)]);
}

async function main() {
	if (!existsSync(join(distDir, "manifest.json"))) {
		throw new Error("Extension is not built. Run the build first.");
	}
	const tempRoot = mkdtempSync(join(tmpdir(), "sapa-extension-smoke-"));
	const catalogDir = join(tempRoot, "catalog");
	const extensionDir = join(tempRoot, "extension");
	const databasePath = join(tempRoot, "smoke.db");
	let backend;
	let context;
	try {
		createCatalogFixture(catalogDir);
		const port = await reservePort();
		backend = startBackend(port, databasePath, catalogDir, tempRoot);
		await waitForHealth(port, backend.child, backend.getLogs);
		const { localCatalogUrl } = copyExtensionWithLocalHostPermission(
			extensionDir,
			port,
		);

		context = await chromium.launchPersistentContext(
			join(tempRoot, "profile"),
			{
				executablePath: findChrome(),
				headless: process.env.HEADED !== "1",
				ignoreDefaultArgs: ["--disable-extensions"],
				args: [
					`--disable-extensions-except=${extensionDir}`,
					`--load-extension=${extensionDir}`,
					"--no-first-run",
					"--no-default-browser-check",
				],
			},
		);
		const worker =
			context.serviceWorkers()[0] ??
			(await context.waitForEvent("serviceworker", { timeout: 15_000 }));
		await worker.evaluate(async (catalogUrl) => {
			await chrome.storage.local.set({ catalogUrl });
		}, localCatalogUrl);

		await context.addInitScript(() => {
			window.__sapaCatalogMessages = [];
			window.addEventListener("message", (event) => {
				if (event.data && event.data.source === "sapa-extension") {
					window.__sapaCatalogMessages.push(event.data);
				}
			});
		});
		await context.route("https://www.twitch.tv/**", async (route) => {
			await route.fulfill({
				status: 200,
				contentType: "text/html",
				body: "<!doctype html><html><body>Twitch smoke page</body></html>",
			});
		});

		const page = await context.newPage();
		await page.goto("https://www.twitch.tv/", {
			waitUntil: "domcontentloaded",
		});
		await page.waitForFunction(
			() =>
				Array.isArray(window.__sapaCatalogMessages) &&
				window.__sapaCatalogMessages.length > 0,
			null,
			{ timeout: 15_000 },
		);
		const messages = await page.evaluate(() => window.__sapaCatalogMessages);
		const ready = messages.find((message) => message.type === "catalog-ready");
		if (!ready) {
			throw new Error(`Catalog did not load: ${JSON.stringify(messages)}`);
		}
		if (ready.status !== "remote") {
			throw new Error(`Expected remote catalog, got ${ready.status}.`);
		}
		const codes = Array.isArray(ready.manifest?.emotes)
			? ready.manifest.emotes.map((emote) => emote.code)
			: [];
		if (!codes.includes("Smoke")) {
			throw new Error(
				`Catalog manifest has no Smoke emote: ${JSON.stringify(codes)}`,
			);
		}
		if (
			!Array.isArray(ready.assets) ||
			!ready.assets.includes("emotes/smoke.svg")
		) {
			throw new Error(
				`Catalog has no smoke asset: ${JSON.stringify(ready.assets)}`,
			);
		}
		process.stdout.write(
			"Browser smoke passed: background fetched catalog without CORS.\n",
		);
	} finally {
		if (context) await context.close().catch(() => {});
		if (backend) await stopBackend(backend.child);
		await sleep(300);
		rmSync(tempRoot, {
			recursive: true,
			force: true,
			maxRetries: 5,
			retryDelay: 200,
		});
	}
}

await main();
