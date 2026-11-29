<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { Author } from './server/api';
	import { avatar, day } from './format';

	let { author, at, children }: { author: Author; at: string; children?: Snippet } = $props();
	const profile = $derived(`/profile/${encodeURIComponent(author.username)}`);
</script>

<div class="article-meta">
	<a href={profile} data-sveltekit-reload><img src={avatar(author)} alt="" /></a>
	<div class="info">
		<a href={profile} class="author" data-sveltekit-reload>{author.username}</a>
		<span class="date">{day(at)}</span>
	</div>
	{@render children?.()}
</div>
