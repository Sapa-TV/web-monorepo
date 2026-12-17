<script lang="ts">
	import type { ArticleBlock, ArticleInline } from "#lib/articles/markdown";

	interface Props {
		blocks: ArticleBlock[];
	}

	let { blocks }: Props = $props();
</script>

{#snippet inlineNodes(nodes: ArticleInline[])}
	{#each nodes as node, nodeIndex (nodeIndex)}
		{#if node.type === "text"}
			{node.text}
		{:else if node.type === "break"}
			<br />
		{:else if node.type === "code"}
			<code>{node.text}</code>
		{:else if node.type === "emphasis"}
			<em>{@render inlineNodes(node.children)}</em>
		{:else if node.type === "strong"}
			<strong>{@render inlineNodes(node.children)}</strong>
		{:else if node.type === "link"}
			<a
				href={node.href}
				target={node.external ? "_blank" : undefined}
				rel={node.external ? "noopener noreferrer" : undefined}
			>
				{@render inlineNodes(node.children)}
			</a>
		{/if}
	{/each}
{/snippet}

{#snippet blockNodes(items: ArticleBlock[])}
	{#each items as block, blockIndex (blockIndex)}
		{#if block.type === "heading"}
			<h2 id={block.id}>{@render inlineNodes(block.children)}</h2>
		{:else if block.type === "paragraph"}
			<p>{@render inlineNodes(block.children)}</p>
		{:else if block.type === "blockquote"}
			<blockquote>{@render blockNodes(block.children)}</blockquote>
		{:else if block.type === "list"}
			{#if block.ordered}
				<ol>
					{#each block.items as item, itemIndex (itemIndex)}
						<li>{@render blockNodes(item)}</li>
					{/each}
				</ol>
			{:else}
				<ul>
					{#each block.items as item, itemIndex (itemIndex)}
						<li>{@render blockNodes(item)}</li>
					{/each}
				</ul>
			{/if}
		{/if}
	{/each}
{/snippet}

<div class="prose">
	{@render blockNodes(blocks)}
</div>

<style>
	.prose {
		color: var(--on-surface);
		font-size: clamp(1.02rem, 0.98rem + 0.2vw, 1.14rem);
		line-height: 1.72;
		overflow-wrap: break-word;
	}

	.prose p {
		margin: 0 0 1.35em;
	}

	.prose h2 {
		margin: 2.4em 0 0.75em;
		scroll-margin-top: calc(var(--site-nav-h) + 1.5rem);
		color: var(--on-background);
		font-family: var(--font-heading);
		font-size: clamp(1.45rem, 1.25rem + 0.8vw, 1.9rem);
		font-weight: 800;
		line-height: 1.18;
		letter-spacing: -0.02em;
		text-wrap: balance;
	}

	.prose h2:first-child {
		margin-top: 0;
	}

	.prose strong {
		color: var(--on-background);
		font-weight: 700;
	}

	.prose em {
		font-style: italic;
	}

	.prose a {
		color: var(--primary);
		text-decoration: underline;
		text-decoration-color: color-mix(in oklch, var(--primary) 45%, transparent);
		text-decoration-thickness: 1px;
		text-underline-offset: 0.2em;
		transition:
			color 0.15s ease,
			text-decoration-color 0.15s ease;
	}

	.prose a:hover {
		color: var(--primary-dim);
		text-decoration-color: var(--primary);
	}

	.prose code {
		padding: 0.12em 0.35em;
		border-radius: 0.35rem;
		background: var(--surface-container-low);
		color: var(--on-surface);
		font-family: var(--font-mono);
		font-size: 0.88em;
		overflow-wrap: anywhere;
	}

	.prose blockquote {
		margin: 1.8em 0;
		padding: 1rem 1.25rem;
		border-left: 3px solid var(--primary);
		border-radius: 0 0.75rem 0.75rem 0;
		background: var(--surface-container-low);
		color: var(--on-surface-variant);
	}

	.prose blockquote p {
		margin: 0;
	}

	.prose blockquote p + p {
		margin-top: 0.9em;
	}

	.prose ul,
	.prose ol {
		margin: 0 0 1.45em;
		padding-left: 1.4em;
	}

	.prose li + li {
		margin-top: 0.55em;
	}

	.prose li::marker {
		color: var(--primary);
	}

	.prose li > p {
		margin: 0;
	}
</style>
