import { mkdtemp, readdir, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { generateApi } from "swagger-typescript-api";

const packageRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const input = resolve(packageRoot, "../../generated/openapi.json");
const templates = resolve(packageRoot, "templates");
const output = resolve(packageRoot, "generated");
const check = process.argv.includes("--check");

async function generate(target) {
	await generateApi({
		input,
		output: target,
		fileName: "Api",
		templates,
		modular: true,
		cleanOutput: true,
		silent: true,
	});
}

async function collectFiles(directory, prefix = "") {
	const entries = await readdir(directory, { withFileTypes: true });
	const files = new Map();
	for (const entry of entries) {
		const relative = prefix ? `${prefix}/${entry.name}` : entry.name;
		const path = join(directory, entry.name);
		if (entry.isDirectory()) {
			for (const [name, content] of await collectFiles(path, relative)) {
				files.set(name, content);
			}
		} else {
			files.set(relative, await readFile(path));
		}
	}
	return files;
}

if (!check) {
	await generate(output);
} else {
	const temporary = await mkdtemp(join(tmpdir(), "sapa-api-client-"));
	try {
		await generate(temporary);
		const generated = await collectFiles(temporary);
		const actual = await collectFiles(output);
		const stale = [];
		const missing = [];
		const unexpected = [];
		for (const [name, content] of generated) {
			const current = actual.get(name);
			if (current === undefined) {
				missing.push(name);
			} else if (!current.equals(content)) {
				stale.push(name);
			}
		}
		for (const name of actual.keys()) {
			if (!generated.has(name)) {
				unexpected.push(name);
			}
		}
		if (stale.length > 0 || missing.length > 0 || unexpected.length > 0) {
			const details = [];
			if (stale.length > 0) {
				details.push(`stale: ${stale.sort().join(", ")}`);
			}
			if (missing.length > 0) {
				details.push(`missing: ${missing.sort().join(", ")}`);
			}
			if (unexpected.length > 0) {
				details.push(`unexpected: ${unexpected.sort().join(", ")}`);
			}
			throw new Error(
				`api-client generated files do not match: ${details.join("; ")}`,
			);
		}
		console.log(`api-client generated files are up to date: ${output}`);
	} finally {
		await rm(temporary, { recursive: true, force: true });
	}
}
