import { fileURLToPath } from 'node:url';

/** GitHub Pages serves a project's site below its name; the workflow says which. */
export default {
  output: 'export',
  basePath: process.env.PAGES_BASE_PATH ?? '',
  env: { NEXT_PUBLIC_BASE: process.env.PAGES_BASE_PATH ?? '' },
  trailingSlash: true,
  images: { unoptimized: true },
  agentRules: false,
  turbopack: { root: fileURLToPath(new URL('.', import.meta.url)) },
};
