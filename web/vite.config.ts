import { fileURLToPath } from 'node:url';
import { themeScript } from '@eric-minassian/design/theme';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  root: fileURLToPath(new URL('.', import.meta.url)),
  plugins: [
    react(),
    tailwindcss(),
    // Sets the theme class before the first paint, so a dark-mode visit never flashes white.
    {
      name: 'ascent-theme-script',
      transformIndexHtml: () => [{ tag: 'script', children: themeScript, injectTo: 'head-prepend' }],
    },
  ],
  worker: { format: 'es' },
  // Hidden source maps: the deploy keeps them private and maps browser errors' stacks with them.
  build: { outDir: 'dist', emptyOutDir: true, sourcemap: 'hidden', target: 'es2022' },
  server: { port: Number(process.env.PORT ?? 5173), strictPort: true },
});
