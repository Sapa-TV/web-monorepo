import { readFileSync } from "node:fs";

const [changelogPath, version] = process.argv.slice(2);
if (!changelogPath || !version) {
	console.error(
		"Usage: node tools/release/changelog-section.mjs <changelog> <version>",
	);
	process.exit(1);
}

const lines = readFileSync(changelogPath, "utf8")
	.replace(/\r\n/g, "\n")
	.split("\n");
const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const heading = new RegExp(
	`^##\\s+\\[?(?:[A-Za-z0-9_.-]+-)?v?${escaped}\\]?(?:\\s|$)`,
);
const start = lines.findIndex((line) => heading.test(line));
if (start === -1) {
	console.error(`Version ${version} not found in ${changelogPath}.`);
	process.exit(1);
}

let end = lines.length;
for (let index = start + 1; index < lines.length; index += 1) {
	if (/^##\s+/.test(lines[index])) {
		end = index;
		break;
	}
}

const section = lines.slice(start, end).join("\n").trim();
if (!section) {
	console.error(
		`Changelog section for ${version} is empty in ${changelogPath}.`,
	);
	process.exit(1);
}
process.stdout.write(`${section}\n`);
