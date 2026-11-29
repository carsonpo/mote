const API = process.env.CONDUIT_API ?? "http://127.0.0.1:6100/api";

export type Author = { username: string; bio: string; image: string };
export type Preview = { slug: string; title: string; description: string; tagList: string[]; createdAt: string; favoritesCount: number; author: Author };
export type Article = Preview & { body: string };
export type Comment = { id: number; createdAt: string; body: string; author: Author };
export type Feed = { articles: Preview[]; articlesCount: number };

async function get<T>(path: string): Promise<T | null> {
  const res = await fetch(API + path);
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`${path}: ${res.status}`);
  return res.json();
}

export const PAGE = 10;
export const feed = async (tag: string, page: number) =>
  (await get<Feed>(`/articles?limit=${PAGE}&offset=${(page - 1) * PAGE}${tag ? `&tag=${encodeURIComponent(tag)}` : ""}`))!;
export const tags = async () => (await get<{ tags: string[] }>("/tags"))!.tags;
export const article = async (slug: string) => (await get<{ article: Article }>(`/articles/${encodeURIComponent(slug)}`))?.article ?? null;
export const comments = async (slug: string) => (await get<{ comments: Comment[] }>(`/articles/${encodeURIComponent(slug)}/comments`))?.comments ?? [];

const long = new Intl.DateTimeFormat("en-US", { month: "long", day: "numeric", year: "numeric", timeZone: "UTC" });
export const day = (iso: string) => long.format(new Date(iso));
export const avatar = (a: Author) => a.image || "/avatar.svg";
