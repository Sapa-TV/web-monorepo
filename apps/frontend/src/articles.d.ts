declare module "*.md?article" {
	const article: import("#lib/articles/markdown").ParsedArticle;
	export default article;
}
