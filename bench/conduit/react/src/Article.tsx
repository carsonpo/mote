import { useMemo } from "react";
import { useLoaderData, type LoaderFunctionArgs } from "react-router";
import { marked } from "marked";
import * as api from "./api";
import { Meta, Tags } from "./Meta";

export async function loader({ params, request }: LoaderFunctionArgs) {
  const [article, comments] = await Promise.all([api.article(params.slug!, request.signal), api.comments(params.slug!, request.signal)]);
  return { article, comments };
}

export function Component() {
  const { article, comments } = useLoaderData<typeof loader>();
  const html = useMemo(() => marked.parse(article.body, { async: false }), [article.body]);
  const heart = <button className="btn btn-sm btn-outline-primary">♥ {article.favoritesCount}</button>;
  return (
    <div className="article-page">
      <div className="banner">
        <div className="container">
          <h1 id="article-title">{article.title}</h1>
          <Meta author={article.author} at={article.createdAt}>{heart}</Meta>
        </div>
      </div>
      <div className="container page">
        <div className="row article-content">
          <div className="col-md-12">
            <div id="article-body" dangerouslySetInnerHTML={{ __html: html }} />
            <Tags tags={article.tagList} />
          </div>
        </div>
        <hr />
        <div className="article-actions">
          <Meta author={article.author} at={article.createdAt}>{heart}</Meta>
        </div>
        <div className="row">
          <div className="col-xs-12 col-md-8 offset-md-2">
            <p>
              <a href="/login">Sign in</a> or <a href="/register">sign up</a> to add comments on this article.
            </p>
            {comments.map((c) => (
              <div className="card" key={c.id}>
                <div className="card-block">
                  <p className="card-text">{c.body}</p>
                </div>
                <div className="card-footer">
                  <a href={`/profile/${encodeURIComponent(c.author.username)}`} className="comment-author">
                    <img src={api.avatar(c.author)} className="comment-author-img" alt="" />
                  </a>
                  &nbsp;
                  <a href={`/profile/${encodeURIComponent(c.author.username)}`} className="comment-author">{c.author.username}</a>
                  <span className="date-posted">{api.day(c.createdAt)}</span>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
