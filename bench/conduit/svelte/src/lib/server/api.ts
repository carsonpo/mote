const API = process.env.CONDUIT_API ?? 'http://127.0.0.1:6100/api';

export type Author = { username: string; bio: string; image: string };
export type Preview = { slug: string; title: string; description: string; tagList: string[]; createdAt: string; favoritesCount: number; author: Author };
export type Article = Preview & { body: string };
export type Comment = { id: number; createdAt: string; body: string; author: Author };
export type Feed = { articles: Preview[]; articlesCount: number };

type Fetch = typeof fetch;

async function get<T>(fetch: Fetch, path: string): Promise<T | null> {
	const res = await fetch(API + path);
	if (res.status === 404) return null;
	if (!res.ok) throw new Error(`${path}: ${res.status}`);
	return res.json();
}

export const PAGE = 10;
export const feed = async (fetch: Fetch, tag: string, page: number) =>
	(await get<Feed>(fetch, `/articles?limit=${PAGE}&offset=${(page - 1) * PAGE}${tag ? `&tag=${encodeURIComponent(tag)}` : ''}`))!;
export const tags = async (fetch: Fetch) => (await get<{ tags: string[] }>(fetch, '/tags'))!.tags;
export const article = async (fetch: Fetch, slug: string) => (await get<{ article: Article }>(fetch, `/articles/${encodeURIComponent(slug)}`))?.article ?? null;
export const comments = async (fetch: Fetch, slug: string) => (await get<{ comments: Comment[] }>(fetch, `/articles/${encodeURIComponent(slug)}/comments`))?.comments ?? [];
