import * as api from './api';

// What the home feed and a tag's feed show.
export async function loadHome(fetch: typeof globalThis.fetch, tag: string, url: URL) {
	const page = Number(url.searchParams.get('page') ?? '1');
	const [feed, tags] = await Promise.all([api.feed(fetch, tag, page), api.tags(fetch)]);
	return { tag, page, feed, tags, pages: Math.ceil(feed.articlesCount / api.PAGE) };
}
