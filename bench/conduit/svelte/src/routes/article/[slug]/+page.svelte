<script lang="ts">
	import Meta from '#lib/Meta.svelte';
	import Tags from '#lib/Tags.svelte';
	import { avatar, day } from '#lib/format';

	let { data } = $props();
	const article = $derived(data.article);
</script>

<svelte:head>
	<title>{article.title} — Conduit</title>
	<meta name="description" content={article.description} />
</svelte:head>

{#snippet heart()}
	<button class="btn btn-sm btn-outline-primary">♥ {article.favoritesCount}</button>
{/snippet}

<div class="article-page">
	<div class="banner">
		<div class="container">
			<h1 id="article-title">{article.title}</h1>
			<Meta author={article.author} at={article.createdAt}>{@render heart()}</Meta>
		</div>
	</div>
	<div class="container page">
		<div class="row article-content">
			<div class="col-md-12">
				<div id="article-body">{@html data.html}</div>
				<Tags tags={article.tagList} />
			</div>
		</div>
		<hr />
		<div class="article-actions">
			<Meta author={article.author} at={article.createdAt}>{@render heart()}</Meta>
		</div>
		<div class="row">
			<div class="col-xs-12 col-md-8 offset-md-2">
				<p>
					<a href="/login" data-sveltekit-reload>Sign in</a> or <a href="/register" data-sveltekit-reload>sign up</a> to add comments on this article.
				</p>
				{#each data.comments as c (c.id)}
					<div class="card">
						<div class="card-block">
							<p class="card-text">{c.body}</p>
						</div>
						<div class="card-footer">
							<a href="/profile/{encodeURIComponent(c.author.username)}" class="comment-author" data-sveltekit-reload>
								<img src={avatar(c.author)} class="comment-author-img" alt="" />
							</a>
							&nbsp;
							<a href="/profile/{encodeURIComponent(c.author.username)}" class="comment-author" data-sveltekit-reload>{c.author.username}</a>
							<span class="date-posted">{day(c.createdAt)}</span>
						</div>
					</div>
				{/each}
			</div>
		</div>
	</div>
</div>
