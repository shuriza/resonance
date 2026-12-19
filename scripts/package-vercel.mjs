import { execFileSync } from 'node:child_process';
import { cp, mkdir, mkdtemp, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const pnpm = process.env.npm_execpath;
if (!pnpm) throw new Error('Jalankan lewat pnpm package:vercel.');

for (const command of ['build:wasm', 'build']) {
	execFileSync(process.execPath, [pnpm, '--filter', 'nada-app', command], {
		cwd: root,
		env: { ...process.env, VITE_API_URL: '/' },
		stdio: 'inherit'
	});
}

const staging = join(await mkdtemp(join(tmpdir(), 'resonance-vercel-')), 'resonance');
const sources = [
	'Cargo.toml', 'Cargo.lock', '.sqlx', 'api/catalog.rs',
	'core/Cargo.toml', 'core/src', 'infra/Cargo.toml', 'infra/src',
	'ytmusic/Cargo.toml', 'ytmusic/src', 'server/Cargo.toml', 'server/src', 'server/migrations'
];

async function copy(source, destination = source) {
	const target = join(staging, destination);
	await mkdir(dirname(target), { recursive: true });
	await cp(join(root, source), target, { recursive: true });
}

await Promise.all(sources.map((source) => copy(source)));

// Cargo memerlukan target untuk semua anggota workspace, meski rilis ini hanya membangun katalog.
for (const member of ['worker', 'app/src-tauri', 'app/src-tauri/media']) {
	await copy(`${member}/Cargo.toml`);
	if (member.startsWith('app/')) await copy(`${member}/build.rs`);
	const src = join(staging, member, 'src');
	await mkdir(src, { recursive: true });
	await writeFile(join(src, 'lib.rs'), '');
	await writeFile(join(src, 'main.rs'), 'fn main() {}\n');
}

await copy('deploy/vercel.json', 'vercel.json');
await copy('app/build', 'public');
await writeFile(join(staging, 'rust-toolchain.toml'), '[toolchain]\nchannel = "1.95.0"\nprofile = "minimal"\n');
console.log(staging);
