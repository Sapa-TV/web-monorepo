<script lang="ts">
	import { resolve } from "$app/paths";
	import { page } from "$app/state";
	import {
		STEAM_YOUTUBE_1200_EN,
		STEAM_YOUTUBE_1200_LOCALES,
		STEAM_YOUTUBE_1200_RU,
		type ArticleLanguage,
	} from "#lib/articles/steam-youtube-1200";
	import ArticleContent from "./ArticleContent.svelte";

	interface Props {
		lang: ArticleLanguage;
	}

	const LABELS: Record<
		ArticleLanguage,
		{
			version: string;
			reading: string;
			toc: string;
			language: string;
			ruLabel: string;
			enLabel: string;
		}
	> = {
		ru: {
			version: "русская версия",
			reading: "мин чтения",
			toc: "Содержание",
			language: "Язык статьи",
			ruLabel: "Русская версия",
			enLabel: "English version",
		},
		en: {
			version: "english version",
			reading: "min read",
			toc: "Contents",
			language: "Article language",
			ruLabel: "Русская версия",
			enLabel: "English version",
		},
	};

	let { lang }: Props = $props();
	let tocOpen = $state(false);
	let current = $derived(
		lang === "en" ? STEAM_YOUTUBE_1200_EN : STEAM_YOUTUBE_1200_RU,
	);
	let labels = $derived(LABELS[lang]);

	$effect(() => {
		const root = document.documentElement;
		const previous = root.lang;
		root.lang = lang;
		return () => {
			root.lang = previous;
		};
	});
</script>

<svelte:head>
	<title>{current.article.title} | Sapa TV</title>
</svelte:head>

{#snippet tocItems()}
	<ol class="toc-list">
		{#each current.article.headings as heading (heading.id)}
			<li>
				<a href={`#${heading.id}`} onclick={() => (tocOpen = false)}>
					{heading.text}
				</a>
			</li>
		{/each}
	</ol>
{/snippet}

<main class="article-page">
	<div class="article-shell">
		<header class="article-head">
			<div class="article-topbar">
				<div class="label-line" aria-hidden="true">
					<span class="label-rule"></span>
					<span class="article-kicker">steam · youtube</span>
					<span class="label-rule"></span>
				</div>
				<nav class="lang-switch" aria-label={labels.language}>
					{#each STEAM_YOUTUBE_1200_LOCALES as locale (locale.lang)}
						<a
							class="lang-link"
							class:active={locale.lang === lang}
							href={`${resolve(locale.route)}${page.url.hash}`}
							hreflang={locale.lang}
							lang={locale.lang}
							aria-label={locale.lang === "ru"
								? labels.ruLabel
								: labels.enLabel}
							aria-current={locale.lang === lang ? "page" : undefined}
						>
							{locale.label}
						</a>
					{/each}
				</nav>
			</div>
			<h1 class="article-title">{current.article.title}</h1>
			<p class="article-meta">
				<span>{current.article.readingMinutes} {labels.reading}</span>
				<span class="meta-sep" aria-hidden="true">/</span>
				<span>{labels.version}</span>
			</p>
		</header>

		<details class="toc-mobile" bind:open={tocOpen}>
			<summary>{labels.toc}</summary>
			<nav>{@render tocItems()}</nav>
		</details>

		<article class="article-body" lang={current.lang}>
			<ArticleContent blocks={current.article.blocks} />
		</article>

		<aside class="toc-desktop" aria-label={labels.toc}>
			<p class="toc-title">{labels.toc}</p>
			<nav>{@render tocItems()}</nav>
		</aside>
	</div>
</main>

<style>
	.article-page {
		padding: clamp(1.75rem, 4vw, 3.25rem) 1.25rem 5rem;
	}

	.article-shell {
		display: grid;
		grid-template-columns: minmax(0, 44rem);
		justify-content: center;
		gap: 1.5rem 3rem;
		width: 100%;
		max-width: 59rem;
		margin: 0 auto;
	}

	.article-head,
	.article-body,
	.toc-mobile {
		grid-column: 1;
		min-width: 0;
	}

	.article-topbar {
		display: flex;
		align-items: center;
		gap: 1rem;
		margin-bottom: 1.1rem;
	}

	.label-line {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		flex: 1;
		min-width: 0;
	}

	.label-rule {
		height: 1px;
		flex: 1;
		background: var(--outline-variant);
	}

	.article-kicker {
		color: var(--on-surface-variant);
		font-family: var(--font-mono);
		font-size: 0.72rem;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		white-space: nowrap;
	}

	.lang-switch {
		display: inline-flex;
		align-items: center;
		gap: 0.15rem;
		flex-shrink: 0;
		padding: 0.2rem;
		border: 1px solid var(--outline-variant);
		border-radius: 999px;
		background: var(--surface-container-low);
	}

	.lang-link {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-width: 2.2rem;
		padding: 0.3rem 0.55rem;
		border-radius: 999px;
		color: var(--on-surface-variant);
		font-family: var(--font-mono);
		font-size: 0.72rem;
		font-weight: 500;
		letter-spacing: 0.08em;
		line-height: 1;
		text-decoration: none;
		transition:
			color 0.15s ease,
			background-color 0.15s ease;
	}

	.lang-link:hover {
		color: var(--on-surface);
	}

	.lang-link.active {
		background: var(--primary);
		color: var(--on-primary);
	}

	.article-title {
		margin: 0 0 0.85rem;
		color: var(--on-background);
		font-family: var(--font-heading);
		font-size: clamp(2rem, 1.45rem + 2.6vw, 3.1rem);
		font-weight: 800;
		line-height: 1.08;
		letter-spacing: -0.03em;
		text-wrap: balance;
	}

	.article-meta {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.55rem 0.75rem;
		margin: 0;
		color: var(--on-surface-variant);
		font-family: var(--font-mono);
		font-size: 0.76rem;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}

	.meta-sep {
		color: var(--outline);
	}

	.toc-mobile {
		border: 1px solid var(--outline-variant);
		border-radius: 0.9rem;
		background: var(--surface-container-low);
	}

	.toc-mobile summary {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		padding: 0.85rem 1rem;
		color: var(--on-surface);
		font-family: var(--font-mono);
		font-size: 0.74rem;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		list-style: none;
		cursor: pointer;
	}

	.toc-mobile summary::-webkit-details-marker {
		display: none;
	}

	.toc-mobile summary::after {
		content: "+";
		color: var(--primary);
		font-size: 1rem;
		line-height: 1;
	}

	.toc-mobile[open] summary::after {
		content: "-";
	}

	.toc-mobile nav {
		padding: 0 1rem 0.9rem;
		border-top: 1px solid var(--outline-variant);
	}

	.toc-desktop {
		display: none;
		min-width: 0;
	}

	.toc-title {
		margin: 0 0 0.9rem;
		color: var(--on-surface-variant);
		font-family: var(--font-mono);
		font-size: 0.72rem;
		letter-spacing: 0.14em;
		text-transform: uppercase;
	}

	.toc-list {
		margin: 0;
		padding: 0;
		list-style: none;
		counter-reset: toc;
	}

	.toc-list li {
		counter-increment: toc;
	}

	.toc-list li + li {
		margin-top: 0.55rem;
	}

	.toc-mobile .toc-list {
		margin-top: 0.75rem;
	}

	.toc-list a {
		display: flex;
		gap: 0.55rem;
		color: var(--on-surface-variant);
		font-size: 0.86rem;
		line-height: 1.4;
		text-decoration: none;
		transition: color 0.15s ease;
	}

	.toc-list a::before {
		content: counter(toc, decimal-leading-zero);
		flex-shrink: 0;
		color: var(--outline);
		font-family: var(--font-mono);
		font-size: 0.7rem;
		line-height: 1.75;
	}

	.toc-list a:hover,
	.toc-list a:hover::before {
		color: var(--primary);
	}

	@media (min-width: 1024px) {
		.article-shell {
			grid-template-columns: minmax(0, 44rem) 12rem;
			row-gap: 2rem;
		}

		.article-head {
			grid-column: 1;
			grid-row: 1;
		}

		.article-body {
			grid-column: 1;
			grid-row: 2;
		}

		.toc-mobile {
			display: none;
		}

		.toc-desktop {
			display: block;
			grid-column: 2;
			grid-row: 1 / span 2;
			position: sticky;
			top: calc(var(--site-nav-h) + 2rem);
			align-self: start;
		}
	}
</style>
