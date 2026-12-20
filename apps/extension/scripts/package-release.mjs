import { execFileSync } from "node:child_process";
import {
	cpSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	readdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { zipSync } from "fflate";
import { chromium } from "playwright-core";

const extensionRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const distDir = join(extensionRoot, "dist");

function parseVersion() {
	const index = process.argv.indexOf("--version");
	const version = index === -1 ? undefined : process.argv[index + 1];
	if (!version) {
		throw new Error(
			"Usage: node scripts/package-release.mjs --version <version>",
		);
	}
	return version;
}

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
		"Run `pnpm --filter extension exec playwright-core install chromium` or set CHROME_PATH to a Chromium build.",
	);
}

function collectFiles(directory, baseDirectory, files) {
	for (const entry of readdirSync(directory, { withFileTypes: true })) {
		const fullPath = join(directory, entry.name);
		if (entry.isDirectory()) {
			collectFiles(fullPath, baseDirectory, files);
		} else if (entry.isFile()) {
			const relativePath = relative(baseDirectory, fullPath)
				.split(sep)
				.join("/");
			files[relativePath] = new Uint8Array(readFileSync(fullPath));
		}
	}
	return files;
}

function packCrx(keyPath, outputPath) {
	const chromePath = findChrome();
	const tempRoot = mkdtempSync(join(tmpdir(), "sapa-extension-pack-"));
	const packDir = join(tempRoot, "extension");
	const profileDir = join(tempRoot, "profile");
	try {
		cpSync(distDir, packDir, { recursive: true });
		execFileSync(chromePath, [
			`--pack-extension=${packDir}`,
			`--pack-extension-key=${keyPath}`,
			`--user-data-dir=${profileDir}`,
			"--headless=new",
			"--no-message-box",
			"--no-sandbox",
		]);
		const crxPath = `${packDir}.crx`;
		if (!existsSync(crxPath)) {
			throw new Error(`Chromium did not produce a CRX artifact at ${crxPath}.`);
		}
		const bytes = readFileSync(crxPath);
		if (bytes.subarray(0, 4).toString("ascii") !== "Cr24") {
			throw new Error("Chromium produced an invalid CRX file.");
		}
		writeFileSync(outputPath, bytes);
	} finally {
		rmSync(tempRoot, {
			recursive: true,
			force: true,
			maxRetries: 5,
			retryDelay: 200,
		});
	}
}

function main() {
	const version = parseVersion();
	const packageJson = JSON.parse(
		readFileSync(join(extensionRoot, "package.json"), "utf8"),
	);
	if (packageJson.version !== version) {
		throw new Error(
			`package.json version ${packageJson.version} does not match release version ${version}.`,
		);
	}
	const manifestPath = join(distDir, "manifest.json");
	if (!existsSync(manifestPath)) {
		throw new Error("Extension is not built. Run the build first.");
	}
	const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
	if (manifest.version !== version) {
		throw new Error(
			`Built manifest version ${manifest.version} does not match release version ${version}.`,
		);
	}
	const keyPath = process.env.EXTENSION_CRX_KEY_PATH;
	if (!keyPath) {
		throw new Error(
			"EXTENSION_CRX_KEY_PATH must point to the PEM private key used to sign the CRX artifact.",
		);
	}
	if (!existsSync(keyPath)) {
		throw new Error(`EXTENSION_CRX_KEY_PATH does not exist: ${keyPath}`);
	}
	const releaseDir = join(extensionRoot, "release");
	mkdirSync(releaseDir, { recursive: true });
	const zipPath = join(releaseDir, `extension-${version}.zip`);
	writeFileSync(
		zipPath,
		zipSync(collectFiles(distDir, distDir, {}), { level: 9 }),
	);
	const crxPath = join(releaseDir, `extension-${version}.crx`);
	packCrx(keyPath, crxPath);
	process.stdout.write(`Wrote ${zipPath}\nWrote ${crxPath}\n`);
}

main();
