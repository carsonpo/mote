import type { Author } from './server/api';

const long = new Intl.DateTimeFormat('en-US', { month: 'long', day: 'numeric', year: 'numeric', timeZone: 'UTC' });
export const day = (iso: string) => long.format(new Date(iso));
export const avatar = (a: Author) => a.image || '/avatar.svg';
export const feedPath = (tag: string, page: number) => (tag ? `/tag/${encodeURIComponent(tag)}` : '/') + (page > 1 ? `?page=${page}` : '');
