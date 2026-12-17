import { describe, expect, it } from "vitest";
import { parseArticle } from "./markdown";

const SOURCE = [
	"# Story title",
	"",
	"Intro.",
	"",
	"## First part",
	"",
	"Text with **bold** and [link](https://example.com).",
	"",
	"## Second part",
	"",
	"> Quoted text.",
	"",
	"- One",
	"- Two",
	"",
	"1. First",
	"2. Second",
	"",
].join("\n");

describe("parseArticle", () => {
	it("extracts title and heading anchors", () => {
		const article = parseArticle(SOURCE);
		expect(article.title).toBe("Story title");
		expect(article.headings.map((heading) => heading.text)).toEqual([
			"First part",
			"Second part",
		]);
		for (const heading of article.headings) {
			expect(heading.id).not.toBe("");
		}
	});

	it("keeps block structure for headings, quotes and lists", () => {
		const article = parseArticle(SOURCE);
		const types = article.blocks.map((block) => block.type);
		expect(types).toEqual([
			"paragraph",
			"heading",
			"paragraph",
			"heading",
			"blockquote",
			"list",
			"list",
		]);
		const lists = article.blocks.filter((block) => block.type === "list");
		expect(lists.map((list) => list.ordered)).toEqual([false, true]);
		expect(lists.map((list) => list.items.length)).toEqual([2, 2]);
	});

	it("marks external links and keeps emphasis", () => {
		const article = parseArticle(SOURCE);
		const paragraph = article.blocks[2];
		expect(paragraph?.type).toBe("paragraph");
		if (paragraph?.type !== "paragraph") return;
		expect(paragraph.children.map((node) => node.type)).toEqual([
			"text",
			"strong",
			"text",
			"link",
			"text",
		]);
		const link = paragraph.children.find((node) => node.type === "link");
		expect(link?.external).toBe(true);
	});

	it("estimates reading time from words", () => {
		expect(parseArticle(SOURCE).readingMinutes).toBe(1);
	});
});
