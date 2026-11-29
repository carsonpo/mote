import { Link, useLoaderData, type LoaderFunctionArgs } from "react-router";
import * as api from "./api";
import { Meta, Tags } from "./Meta";

export async function loader({ params, request }: LoaderFunctionArgs) {
  const tag = params.tag ?? "";
  const page = Number(new URL(request.url).searchParams.get("page") ?? "1");
  const [feed, tags] = await Promise.all([api.feed(tag, page, request.signal), api.tags(request.signal)]);
  return { tag, page, feed, tags };
}

const feedPath = (tag: string, page: number) => (tag ? `/tag/${encodeURIComponent(tag)}` : "/") + (page > 1 ? `?page=${page}` : "");

export default function Home() {
  const { tag, page, feed, tags } = useLoaderData<typeof loader>();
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
                  <Link id="tab-global" className={tag ? "nav-link" : "nav-link active"} to="/">Global Feed</Link>
                </li>
                {tag && (
                  <li className="nav-item">
                    <Link id="tab-tag" className="nav-link active" to={feedPath(tag, 1)}># {tag}</Link>
                  </li>
                )}
              </ul>
            </div>
            {feed.articles.map((a) => (
              <div className="article-preview" key={a.slug}>
                <Meta author={a.author} at={a.createdAt}>
                  <button className="btn btn-outline-primary btn-sm pull-xs-right">♥ {a.favoritesCount}</button>
                </Meta>
                <Link to={`/article/${a.slug}`} className="preview-link">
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
                    <Link className="page-link" to={feedPath(tag, n)}>{n}</Link>
                  </li>
                ))}
              </ul>
            )}
          </div>
          <div className="col-md-3">
            <div className="sidebar">
              <p>Popular Tags</p>
              <div className="tag-list">
                {tags.map((t) => <Link key={t} to={feedPath(t, 1)} className="tag-pill tag-default">{t}</Link>)}
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
