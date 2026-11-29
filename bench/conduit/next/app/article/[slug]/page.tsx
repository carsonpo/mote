import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { marked } from "marked";
import * as api from "@/lib/api";
import { Meta, Tags } from "../../meta";

type Props = { params: Promise<{ slug: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const article = await api.article((await params).slug);
  return article ? { title: `${article.title} — Conduit`, description: article.description } : {};
}

export default async function Page({ params }: Props) {
  const { slug } = await params;
  const [article, comments] = await Promise.all([api.article(slug), api.comments(slug)]);
  if (!article) notFound();
  const html = marked.parse(article.body, { async: false });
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
