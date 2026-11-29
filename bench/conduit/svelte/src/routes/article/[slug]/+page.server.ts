import { error } from '@sveltejs/kit';
import { marked } from 'marked';
import * as api from '#lib/server/api';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async ({ fetch, params }) => {
	const [article, comments] = await Promise.all([api.article(fetch, params.slug), api.comments(fetch, params.slug)]);
	if (!article) error(404, 'Not found');
	const { body, ...rest } = article;
	return { article: rest, html: marked.parse(body, { async: false }), comments };
};
