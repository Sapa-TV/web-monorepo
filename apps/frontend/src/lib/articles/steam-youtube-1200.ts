import en from "./steam-youtube-1200/en.md?article";
import ru from "./steam-youtube-1200/ru.md?article";
import type { ParsedArticle } from "./markdown";

export type ArticleLanguage = "ru" | "en";

export interface ArticleLocale {
	lang: ArticleLanguage;
	label: string;
	route: "article/steam-youtube-1200" | "article/steam-youtube-1200/en";
	article: ParsedArticle;
}

export const STEAM_YOUTUBE_1200_RU: ArticleLocale = {
	lang: "ru",
	label: "RU",
	route: "article/steam-youtube-1200",
	article: ru,
};

export const STEAM_YOUTUBE_1200_EN: ArticleLocale = {
	lang: "en",
	label: "EN",
	route: "article/steam-youtube-1200/en",
	article: en,
};

export const STEAM_YOUTUBE_1200_LOCALES: ArticleLocale[] = [
	STEAM_YOUTUBE_1200_RU,
	STEAM_YOUTUBE_1200_EN,
];
