// Menjalankan PostgreSQL dan Redis portable untuk pengembangan di Windows tanpa Docker.
// Biner diunduh sekali ke .dev/ (tidak masuk git) dan checksum SHA-256-nya diperiksa.
// macOS dan Linux: pakai `docker compose -f deploy/docker-compose.yml up`.
//
//   pnpm services          jalankan keduanya (Ctrl+C untuk berhenti)
//   pnpm services --reset  hapus data database lalu mulai dari kosong

import { createHash } from 'node:crypto';
import { createReadStream, existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { execFileSync, spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DEV = path.join(ROOT, '.dev');
const PG_PORT = 54329;
const REDIS_PORT = 63790;

const PACKAGES = {
	postgres: {
		url: 'https://github.com/theseus-rs/postgresql-binaries/releases/download/18.7.0/postgresql-18.7.0-x86_64-pc-windows-msvc.zip',
		sha256: '64948bd862b2f9c253067d3476e971b8b31291376fb004c5c7d5d016509401f7',
		dir: 'postgresql-18.7.0-x86_64-pc-windows-msvc'
	},
	redis: {
		url: 'https://github.com/redis-windows/redis-windows/releases/download/8.12.2/Redis-8.12.2-Windows-x64-msys2.zip',
		sha256: '885bbe7c561448d65b7330a74b173a215a9003ef6299eaf765d6e0f9f775c16a',
		dir: 'Redis-8.12.2-Windows-x64-msys2'
	}
};

if (process.platform !== 'win32') {
	console.error('Skrip ini khusus Windows. Di macOS/Linux: docker compose -f deploy/docker-compose.yml up');
	process.exit(1);
}

async function sha256(file) {
	const hash = createHash('sha256');
	for await (const chunk of createReadStream(file)) hash.update(chunk);
	return hash.digest('hex');
}

async function ensure(name) {
	const pkg = PACKAGES[name];
	const base = path.join(DEV, name);
	const target = path.join(base, pkg.dir);
	if (existsSync(target)) return target;
	mkdirSync(base, { recursive: true });
	const zip = path.join(base, 'paket.zip');
	console.log(`[layanan] mengunduh ${name}...`);
	const response = await fetch(pkg.url);
	if (!response.ok) throw new Error(`unduhan ${name} gagal: HTTP ${response.status}`);
	await writeFile(zip, Buffer.from(await response.arrayBuffer()));
	const digest = await sha256(zip);
	if (digest !== pkg.sha256) {
		rmSync(zip);
		throw new Error(`checksum ${name} tidak cocok (${digest}); unduhan dibuang`);
	}
	// tar bawaan Windows bisa mengekstrak zip.
	execFileSync('tar', ['-xf', zip, '-C', base]);
	rmSync(zip);
	return target;
}

function log(name, stream) {
	let rest = '';
	stream.setEncoding('utf8');
	stream.on('data', (chunk) => {
		const lines = (rest + chunk).split(/\r?\n/);
		rest = lines.pop() ?? '';
		for (const line of lines) if (line.trim()) console.log(`[${name}] ${line}`);
	});
}

const reset = process.argv.includes('--reset');
const pgDir = await ensure('postgres');
const redisDir = await ensure('redis');
const bin = (exe) => path.join(pgDir, 'bin', `${exe}.exe`);
const data = path.join(DEV, 'pg-data');
if (reset && existsSync(data)) {
	rmSync(data, { recursive: true, force: true });
	console.log('[layanan] data PostgreSQL dihapus');
}
if (!existsSync(data)) {
	const pw = path.join(DEV, 'pg-pass.txt');
	writeFileSync(pw, 'nada');
	execFileSync(bin('initdb'), ['-D', data, '-U', 'nada', '--auth=scram-sha-256', `--pwfile=${pw}`, '-E', 'UTF8', '--locale=C'], { stdio: 'ignore' });
	rmSync(pw);
}

const postgres = spawn(bin('postgres'), ['-D', data, '-p', String(PG_PORT), '-c', 'listen_addresses=127.0.0.1', '-c', 'shared_buffers=64MB', '-c', 'max_connections=120', '-c', 'log_min_messages=warning'], { stdio: ['ignore', 'pipe', 'pipe'] });
log('postgres', postgres.stdout);
log('postgres', postgres.stderr);
const redis = spawn(path.join(redisDir, 'redis-server.exe'), ['--port', String(REDIS_PORT), '--bind', '127.0.0.1', '--save', '', '--appendonly', 'no', '--maxmemory', '128mb'], { cwd: redisDir, stdio: ['ignore', 'pipe', 'pipe'] });
log('redis', redis.stderr);

const env = { ...process.env, PGPASSWORD: 'nada' };
const psql = (db, sql) => execFileSync(bin('psql'), ['-h', '127.0.0.1', '-p', String(PG_PORT), '-U', 'nada', '-d', db, '-tAc', sql], { env, encoding: 'utf8' }).trim();
let ready = false;
for (let i = 0; i < 60 && !ready; i++) {
	try {
		ready = psql('postgres', 'select 1') === '1';
	} catch {
		await new Promise((r) => setTimeout(r, 500));
	}
}
if (!ready) {
	console.error('[layanan] PostgreSQL tidak siap dalam 30 detik');
	postgres.kill();
	redis.kill();
	process.exit(1);
}
if (psql('postgres', "select 1 from pg_database where datname = 'nada'") !== '1') psql('postgres', 'create database nada');
console.log(`[layanan] siap: postgres://nada:nada@127.0.0.1:${PG_PORT}/nada dan redis://127.0.0.1:${REDIS_PORT}`);

let stopping = false;
function stop() {
	if (stopping) return;
	stopping = true;
	console.log('[layanan] menghentikan...');
	try {
		execFileSync(bin('pg_ctl'), ['-D', data, 'stop', '-m', 'fast'], { stdio: 'ignore' });
	} catch {
		postgres.kill();
	}
	redis.kill();
	process.exit(0);
}
process.on('SIGINT', stop);
process.on('SIGTERM', stop);
postgres.on('exit', (code) => !stopping && (console.error(`[layanan] PostgreSQL berhenti (kode ${code})`), stop()));
redis.on('exit', (code) => !stopping && (console.error(`[layanan] Redis berhenti (kode ${code})`), stop()));
