import MarkdownIt from "markdown-it";
import type { Token } from "markdown-it";
import anchor from "markdown-it-anchor";

export type ArticleInline =
	| { type: "text"; text: string }
	| { type: "break" }
	| { type: "code"; text: string }
	| { type: "emphasis"; children: ArticleInline[] }
	| { type: "strong"; children: ArticleInline[] }
	| {
			type: "link";
			href: string;
			external: boolean;
			children: ArticleInline[];
	  };

export type ArticleBlock =
	| { type: "heading"; id: string; children: ArticleInline[] }
	| { type: "paragraph"; children: ArticleInline[] }
	| { type: "blockquote"; children: ArticleBlock[] }
	| { type: "list"; ordered: boolean; items: ArticleBlock[][] };

export interface ArticleHeading {
	id: string;
	text: string;
}

export interface ParsedArticle {
	title: string;
	blocks: ArticleBlock[];
	headings: ArticleHeading[];
	readingMinutes: number;
}

const WORDS_PER_MINUTE = 180;
const SECTION_PREFIX = "section-";
const TITLE_TOKEN_COUNT = 3;
const INLINE_BLOCK_TOKEN_COUNT = 3;

function attrString(token: Token, name: string): string {
	const value = token.attrGet(name);
	return value == null ? "" : String(value);
}

function isExternal(href: string): boolean {
	return href.startsWith("http://") || href.startsWith("https://");
}

function parseInlineTokens(
	tokens: Token[],
	start: number,
	closeType: string | null,
): { nodes: ArticleInline[]; next: number } {
	const nodes: ArticleInline[] = [];
	let index = start;

	while (index < tokens.length) {
		const token = tokens[index];
		if (closeType !== null && token.type === closeType) {
			return { nodes, next: index + 1 };
		}
		if (token.type === "text") {
			nodes.push({ type: "text", text: token.content });
			index += 1;
		} else if (token.type === "softbreak") {
			nodes.push({ type: "text", text: " " });
			index += 1;
		} else if (token.type === "hardbreak") {
			nodes.push({ type: "break" });
			index += 1;
		} else if (token.type === "code_inline") {
			nodes.push({ type: "code", text: token.content });
			index += 1;
		} else if (token.type === "em_open") {
			const inner = parseInlineTokens(tokens, index + 1, "em_close");
			nodes.push({ type: "emphasis", children: inner.nodes });
			index = inner.next;
		} else if (token.type === "strong_open") {
			const inner = parseInlineTokens(tokens, index + 1, "strong_close");
			nodes.push({ type: "strong", children: inner.nodes });
			index = inner.next;
		} else if (token.type === "link_open") {
			const href = attrString(token, "href");
			const inner = parseInlineTokens(tokens, index + 1, "link_close");
			nodes.push({
				type: "link",
				href,
				external: isExternal(href),
				children: inner.nodes,
			});
			index = inner.next;
		} else {
			index += 1;
		}
	}

	return { nodes, next: index };
}

function parseInline(token: Token | undefined): ArticleInline[] {
	return parseInlineTokens(token?.children ?? [], 0, null).nodes;
}

function collectBlocks(
	tokens: Token[],
	start: number,
	closeType: string | null,
): { blocks: ArticleBlock[]; next: number } {
	const blocks: ArticleBlock[] = [];
	let index = start;

	while (index < tokens.length) {
		const token = tokens[index];
		if (closeType !== null && token.type === closeType) {
			return { blocks, next: index + 1 };
		}
		if (token.type === "heading_open") {
			const inline = tokens[index + 1];
			blocks.push({
				type: "heading",
				id: attrString(token, "id"),
				children: parseInline(inline),
			});
			index += INLINE_BLOCK_TOKEN_COUNT;
		} else if (token.type === "paragraph_open") {
			const inline = tokens[index + 1];
			blocks.push({ type: "paragraph", children: parseInline(inline) });
			index += INLINE_BLOCK_TOKEN_COUNT;
		} else if (token.type === "blockquote_open") {
			const inner = collectBlocks(tokens, index + 1, "blockquote_close");
			blocks.push({ type: "blockquote", children: inner.blocks });
			index = inner.next;
		} else if (
			token.type === "bullet_list_open" ||
			token.type === "ordered_list_open"
		) {
			const ordered = token.type === "ordered_list_open";
			const listClose = ordered ? "ordered_list_close" : "bullet_list_close";
			const items: ArticleBlock[][] = [];
			index += 1;
			while (index < tokens.length && tokens[index].type !== listClose) {
				const item = tokens[index];
				if (item.type === "list_item_open") {
					const content = collectBlocks(tokens, index + 1, "list_item_close");
					items.push(content.blocks);
					index = content.next;
				} else {
					index += 1;
				}
			}
			if (index < tokens.length) index += 1;
			blocks.push({ type: "list", ordered, items });
		} else {
			index += 1;
		}
	}

	return { blocks, next: index };
}

export function parseArticle(source: string): ParsedArticle {
	let sectionIndex = 0;
	const md = new MarkdownIt({ html: false, linkify: true }).use(anchor, {
		level: 2,
		tabIndex: false,
		slugify: () => {
			sectionIndex += 1;
			return `${SECTION_PREFIX}${sectionIndex}`;
		},
	});
	const tokens = md.parse(source, {});
	const headings: ArticleHeading[] = [];
	let title = "";
	let titleIndex: number | null = null;

	tokens.forEach((token, index) => {
		if (token.type !== "heading_open") return;
		const inline = tokens[index + 1];
		if (token.tag === "h1" && titleIndex === null) {
			title = inline?.content ?? "";
			titleIndex = index;
		}
		if (token.tag === "h2") {
			headings.push({
				id: attrString(token, "id"),
				text: inline?.content ?? "",
			});
		}
	});

	if (titleIndex !== null) {
		tokens.splice(titleIndex, TITLE_TOKEN_COUNT);
	}

	const wordCount = source.match(/[\p{L}\p{N}]+/gu)?.length ?? 0;

	return {
		title,
		blocks: collectBlocks(tokens, 0, null).blocks,
		headings,
		readingMinutes: Math.max(1, Math.round(wordCount / WORDS_PER_MINUTE)),
	};
}
