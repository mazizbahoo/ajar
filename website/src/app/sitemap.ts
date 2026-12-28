import type { MetadataRoute } from 'next';
import { docs } from '../lib/docs';
import { address } from '../lib/site';

export const dynamic = 'force-static';
export default function sitemap(): MetadataRoute.Sitemap {
  return ['/', '/changelog/', '/roadmap/', ...docs.map((d) => d.href)].map((path) => ({ url: `${address}${path}` }));
}
