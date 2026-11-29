import Link from "next/link";
import * as api from "@/lib/api";
import { Meta, Tags } from "./meta";

const feedPath = (tag: string, page: number) => (tag ? `/tag/${encodeURIComponent(tag)}` : "/") + (page > 1 ? `?page=${page}` : "");

// The home feed and a tag's: one page, drawn on the server for each request.
export async function Home({ tag, page }: { tag: string; page: number }) {
  const [feed, tags] = await Promise.all([api.feed(tag, page), api.tags()]);
  const pages = Array.from({ length: Math.ceil(feed.articlesCount / api.PAGE) }, (_, i) => i + 1);
  return (
    <div className="home-page">
      <div className="banner">
        <div className="container">
          <h1 className="logo-font">conduit</h1>
          <p>A place to share your knowledge.</p>
        </div>
      </div>
      <div className="container page">
        <div className="row">
          <div className="col-md-9">
            <div className="feed-toggle">
              <ul className="nav nav-pills outline-active">
                <li className="nav-item">
                  <Link id="tab-global" className={tag ? "nav-link" : "nav-link active"} href="/">Global Feed</Link>
                </li>
                {tag && (
                  <li className="nav-item">
                    <Link id="tab-tag" className="nav-link active" href={feedPath(tag, 1)}># {tag}</Link>
                  </li>
                )}
              </ul>
            </div>
            {feed.articles.map((a) => (
              <div className="article-preview" key={a.slug}>
                <Meta author={a.author} at={a.createdAt}>
                  <button className="btn btn-outline-primary btn-sm pull-xs-right">♥ {a.favoritesCount}</button>
                </Meta>
                <Link href={`/article/${a.slug}`} className="preview-link">
                  <h1>{a.title}</h1>
                  <p>{a.description}</p>
                  <span>Read more...</span>
                  <Tags tags={a.tagList} />
                </Link>
              </div>
            ))}
            {feed.articles.length === 0 && <div className="article-preview">No articles are here... yet.</div>}
            {pages.length > 1 && (
              <ul className="pagination">
                {pages.map((n) => (
                  <li key={n} className={n === page ? "page-item active" : "page-item"}>
                    <Link className="page-link" href={feedPath(tag, n)}>{n}</Link>
                  </li>
                ))}
              </ul>
            )}
          </div>
          <div className="col-md-3">
            <div className="sidebar">
              <p>Popular Tags</p>
              <div className="tag-list">
                {tags.map((t) => <Link key={t} href={feedPath(t, 1)} className="tag-pill tag-default">{t}</Link>)}
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
