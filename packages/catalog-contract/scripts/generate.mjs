import { mkdir, rm, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { generateApi } from "swagger-typescript-api";

const packageRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const input = resolve(packageRoot, "../../generated/catalog.openapi.json");
const output = resolve(packageRoot, "generated");

const { files } = await generateApi({
	input,
	generateClient: false,
	enumStyle: "union",
	modular: true,
	silent: true,
});

if (files.length !== 1 || files[0].fileName !== "data-contracts") {
	const names = files
		.map((file) => `${file.fileName}${file.fileExtension}`)
		.join(", ");
	throw new Error(`expected only data-contracts.ts, got: ${names}`);
}

const [contract] = files;

await rm(output, { recursive: true, force: true });
await mkdir(output, { recursive: true });
await writeFile(
	join(output, `${contract.fileName}${contract.fileExtension}`),
	`// Generated from generated/catalog.openapi.json by swagger-typescript-api. Do not edit.\n\n${contract.fileContent}`,
);
