import { createReadStream } from 'node:fs';
import { stat } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';
import type { Plugin } from 'vite';
import tailwindcss from '@tailwindcss/vite';
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';

/** Menyajikan karakter dari `data/tema` di `/tema`, hanya saat pengembangan. Gambar di folder itu milik
 * pihak lain, jadi sengaja tidak masuk git maupun hasil `pnpm build`. Lihat docs/tema-karakter.md. */
function localCharacters(): Plugin {
	const folder = fileURLToPath(new URL('../data/tema/', import.meta.url));
	const types: Record<string, string> = { json: 'application/json', webp: 'image/webp' };
	return {
		name: 'nada:tema-lokal',
		apply: 'serve',
		configureServer(server) {
			server.middlewares.use('/tema', async (request, response, next) => {
				const name = /^\/([a-z0-9-]+\.(json|webp))(\?|$)/.exec(request.url ?? '');
				const file = name && folder + name[1];
				if (!file || !(await stat(file).catch(() => null))?.isFile()) return next();
				response.setHeader('Content-Type', types[name[2]]);
				response.setHeader('Cache-Control', 'no-cache');
				createReadStream(file).pipe(response);
			});
		}
	};
}

// Satu build untuk web dan Tauri: SPA statis dengan halaman cadangan index.html.
export default defineConfig({
	plugins: [
		tailwindcss(),
		localCharacters(),
		sveltekit({
			compilerOptions: {
				runes: ({ filename }) => (filename.split(/[/\\]/).includes('node_modules') ? undefined : true)
			},
			adapter: adapter({ fallback: 'index.html' }),
			// Hanya untuk web. Aplikasi Tauri punya kebijakan sendiri di tauri.conf.json.
			csp: process.env.TAURI_ENV_PLATFORM
				? undefined
				: {
						mode: 'hash',
						directives: { 'script-src': ['self', 'wasm-unsafe-eval'], 'object-src': ['none'], 'base-uri': ['none'] }
					}
		})
	],
	// Tauri membutuhkan port tetap dan tidak membersihkan layar saat dev.
	clearScreen: false,
	server: { port: 5173, strictPort: true },
	envPrefix: ['VITE_', 'TAURI_ENV_'],
	build: { target: 'es2022' },
	test: {
		expect: { requireAssertions: true },
		projects: [
			{
				extends: './vite.config.ts',
				test: {
					name: 'unit',
					environment: 'node',
					include: ['src/**/*.{test,spec}.{js,ts}']
				}
			}
		]
	}
});
