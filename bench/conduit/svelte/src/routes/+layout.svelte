<script lang="ts">
	import { page } from '$app/state';
	import '../conduit.css';

	let { children } = $props();
</script>

<svelte:head>
	<title>Conduit</title>
	<meta name="description" content="A place to share your knowledge." />
</svelte:head>

<nav class="navbar navbar-light">
	<div class="container">
		<a class="navbar-brand" href="/">conduit</a>
		<ul class="nav navbar-nav pull-xs-right">
			<li class="nav-item"><a class="nav-link" class:active={page.url.pathname === '/'} href="/">Home</a></li>
			<li class="nav-item"><a class="nav-link" href="/login" data-sveltekit-reload>Sign in</a></li>
			<li class="nav-item"><a class="nav-link" href="/register" data-sveltekit-reload>Sign up</a></li>
		</ul>
	</div>
</nav>

{@render children()}

<footer>
	<div class="container">
		<a href="/" class="logo-font">conduit</a>
		<span class="attribution">An interactive learning project. Code &amp; design licensed under MIT.</span>
	</div>
</footer>
