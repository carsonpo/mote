// adapter-node's handler behind a compression middleware, as SvelteKit's adapter-node page describes for
// a server with no proxy in front to compress its answers (the files it built are served compressed ahead).
//   PORT=6105 node server.js
import polka from 'polka';
import compression from '@polka/compression';
import { handler } from './build/handler.js';

const port = +(process.env.PORT || 3000);
polka()
	.use(compression())
	.use(handler)
	.listen(port, '127.0.0.1', () => console.log(`conduit sveltekit on http://127.0.0.1:${port}`));
