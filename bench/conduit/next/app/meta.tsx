import type { ReactNode } from "react";
import { avatar, day, type Author } from "@/lib/api";

export function Meta({ author, at, children }: { author: Author; at: string; children?: ReactNode }) {
  const profile = `/profile/${encodeURIComponent(author.username)}`;
  return (
    <div className="article-meta">
      <a href={profile}><img src={avatar(author)} alt="" /></a>
      <div className="info">
        <a href={profile} className="author">{author.username}</a>
        <span className="date">{day(at)}</span>
      </div>
      {children}
    </div>
  );
}

export function Tags({ tags }: { tags: string[] }) {
  return (
    <ul className="tag-list">
      {tags.map((t) => <li key={t} className="tag-default tag-pill tag-outline">{t}</li>)}
    </ul>
  );
}
