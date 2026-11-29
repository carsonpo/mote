const API: string = import.meta.env.VITE_CONDUIT_API ?? "http://127.0.0.1:6100/api";

export type Author = { username: string; bio: string; image: string };
export type Preview = { slug: string; title: string; description: string; tagList: string[]; createdAt: string; favoritesCount: number; author: Author };
export type Article = Preview & { body: string };
export type Comment = { id: number; createdAt: string; body: string; author: Author };
export type Feed = { articles: Preview[]; articlesCount: number };

async function get<T>(path: string, signal?: AbortSignal): Promise<T> {
  const res = await fetch(API + path, { signal });
  if (!res.ok) throw new Response(null, { status: res.status });
  return res.json();
}

export const PAGE = 10;
export const feed = (tag: string, page: number, signal?: AbortSignal) =>
  get<Feed>(`/articles?limit=${PAGE}&offset=${(page - 1) * PAGE}${tag ? `&tag=${encodeURIComponent(tag)}` : ""}`, signal);
export const tags = (signal?: AbortSignal) => get<{ tags: string[] }>("/tags", signal).then((r) => r.tags);
export const article = (slug: string, signal?: AbortSignal) => get<{ article: Article }>(`/articles/${encodeURIComponent(slug)}`, signal).then((r) => r.article);
export const comments = (slug: string, signal?: AbortSignal) => get<{ comments: Comment[] }>(`/articles/${encodeURIComponent(slug)}/comments`, signal).then((r) => r.comments);

const long = new Intl.DateTimeFormat("en-US", { month: "long", day: "numeric", year: "numeric", timeZone: "UTC" });
export const day = (iso: string) => long.format(new Date(iso));
export const avatar = (a: Author) => a.image || "/avatar.svg";
