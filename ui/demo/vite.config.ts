import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

/** The app's own interface with `core.ts` behind it, as a page the homepage puts in a frame. */
export default defineConfig({
  root: fileURLToPath(new URL('.', import.meta.url)),
  base: './',
  plugins: [react()],
  build: { outDir: '../../website/public/demo', emptyOutDir: true, target: 'es2022', cssMinify: true, assetsInlineLimit: 0 },
  clearScreen: false,
});
