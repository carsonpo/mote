<script lang="ts">
	let { tags }: { tags: string[] } = $props();
</script>

<ul class="tag-list">
	{#each tags as t (t)}
		<li class="tag-default tag-pill tag-outline">{t}</li>
	{/each}
</ul>
