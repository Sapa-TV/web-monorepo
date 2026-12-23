import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { generateApi } from "swagger-typescript-api";

const packageRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const input = resolve(packageRoot, "../../generated/openapi.json");
const output = resolve(packageRoot, "src/generated");
const check = process.argv.includes("--check");
const protocolNames = [
	"WsAuthRole",
	"WsClientMessage",
	"WsServerMessage",
	"PublicWsServerMessage",
];

async function protocolSpec() {
	const spec = JSON.parse(await readFile(input, "utf8"));
	const schemas = {};
	const queue = [...protocolNames];
	while (queue.length > 0) {
		const name = queue.pop();
		if (!name || schemas[name]) continue;
		const schema = spec.components?.schemas?.[name];
		if (!schema) continue;
		schemas[name] = schema;
		const refs =
			JSON.stringify(schema).match(/#\/components\/schemas\/[A-Za-z0-9_]+/g) ??
			[];
		for (const ref of refs) queue.push(ref.split("/").pop());
	}
	return { ...spec, components: { ...spec.components, schemas } };
}

async function generate(target, specPath) {
	await generateApi({
		input: specPath,
		output: target,
		fileName: "protocol",
		generateClient: false,
		enumStyle: "union",
		cleanOutput: true,
		silent: true,
	});
}

const temporary = await mkdtemp(join(tmpdir(), "sapa-ws-client-"));
try {
	const specPath = join(temporary, "openapi.json");
	await writeFile(specPath, JSON.stringify(await protocolSpec()));
	const generated = join(temporary, "out");
	await generate(check ? generated : output, specPath);
	if (check) {
		const expected = await readFile(join(generated, "protocol.ts"));
		const actual = await readFile(join(output, "protocol.ts")).catch(
			() => null,
		);
		if (actual === null) {
			throw new Error(
				`ws-client generated file is missing: ${join(output, "protocol.ts")}`,
			);
		}
		if (!actual.equals(expected)) {
			throw new Error(
				`ws-client generated file is stale: ${join(output, "protocol.ts")}`,
			);
		}
		console.log(
			`ws-client generated file is up to date: ${join(output, "protocol.ts")}`,
		);
	}
} finally {
	await rm(temporary, { recursive: true, force: true });
}
