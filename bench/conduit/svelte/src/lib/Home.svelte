<script lang="ts">
	import type { Feed } from './server/api';
	import { feedPath } from './format';
	import Meta from './Meta.svelte';
	import Tags from './Tags.svelte';

	let { data }: { data: { tag: string; page: number; feed: Feed; tags: string[]; pages: number } } = $props();
</script>

<div class="home-page">
	<div class="banner">
		<div class="container">
			<h1 class="logo-font">conduit</h1>
			<p>A place to share your knowledge.</p>
		</div>
	</div>
	<div class="container page">
		<div class="row">
			<div class="col-md-9">
				<div class="feed-toggle">
					<ul class="nav nav-pills outline-active">
						<li class="nav-item">
							<a id="tab-global" class="nav-link" class:active={!data.tag} href="/">Global Feed</a>
						</li>
						{#if data.tag}
							<li class="nav-item">
								<a id="tab-tag" class="nav-link active" href={feedPath(data.tag, 1)}># {data.tag}</a>
							</li>
						{/if}
					</ul>
				</div>
				{#each data.feed.articles as a (a.slug)}
					<div class="article-preview">
						<Meta author={a.author} at={a.createdAt}>
							<button class="btn btn-outline-primary btn-sm pull-xs-right">♥ {a.favoritesCount}</button>
						</Meta>
						<a href="/article/{a.slug}" class="preview-link">
							<h1>{a.title}</h1>
							<p>{a.description}</p>
							<span>Read more...</span>
							<Tags tags={a.tagList} />
						</a>
					</div>
				{:else}
					<div class="article-preview">No articles are here... yet.</div>
				{/each}
				{#if data.pages > 1}
					<ul class="pagination">
						{#each { length: data.pages }, i (i)}
							<li class="page-item" class:active={i + 1 === data.page}>
								<a class="page-link" href={feedPath(data.tag, i + 1)}>{i + 1}</a>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
			<div class="col-md-3">
				<div class="sidebar">
					<p>Popular Tags</p>
					<div class="tag-list">
						{#each data.tags as t (t)}
							<a href={feedPath(t, 1)} class="tag-pill tag-default">{t}</a>
						{/each}
					</div>
				</div>
			</div>
		</div>
	</div>
</div>
