// Mengisi server lokal dengan data contoh lewat API sungguhan: unggah, transcoding worker, rilis,
// suka, playlist, dan riwayat putar. Audio dan sampul dibuat FFmpeg (nada sintetis dan gradasi),
// jadi tidak ada materi berhak cipta. Hanya untuk pengembangan lokal.
//
//   pnpm seed    (server API, worker, dan layanan harus sudah berjalan)

import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const API = process.env.API_URL ?? 'http://localhost:8080';
const PASSWORD = 'nada-lokal-123';

const ARTISTS = [
	{
		email: 'musisi1@nada.test',
		name: 'Contoh Arpeggio',
		bio: 'Akun contoh untuk pengembangan. Semua lagu di sini nada sintetis buatan FFmpeg.',
		releases: [
			{
				title: 'Nada Uji Minor',
				albumType: 'ep',
				daysAgo: 12,
				colors: ['0x14213d', '0x5d6a85'],
				tracks: [
					{ title: 'Arpeggio A Minor', notes: [220, 261.63, 329.63, 440], step: 0.5, seconds: 48 },
					{ title: 'Arpeggio D Minor', notes: [293.66, 349.23, 440, 587.33], step: 0.4, seconds: 42 },
					{ title: 'Langkah Lambat', notes: [196, 233.08, 293.66, 233.08], step: 1, seconds: 64 }
				]
			},
			{
				title: 'Pentatonik',
				albumType: 'single',
				daysAgo: 3,
				colors: ['0x3a1c32', '0xd98f4e'],
				tracks: [{ title: 'Pentatonik Cepat', notes: [261.63, 293.66, 329.63, 392, 440, 392, 329.63, 293.66], step: 0.25, seconds: 56 }]
			}
		]
	},
	{
		email: 'musisi2@nada.test',
		name: 'Contoh Mayor',
		bio: 'Akun contoh kedua untuk pengembangan.',
		releases: [
			{
				title: 'Skala Mayor',
				albumType: 'album',
				daysAgo: 30,
				colors: ['0x0e3b3a', '0xa9d8b8'],
				tracks: [
					{ title: 'C Mayor Naik', notes: [261.63, 329.63, 392, 523.25], step: 0.5, seconds: 52 },
					{ title: 'G Mayor Turun', notes: [783.99, 587.33, 493.88, 392], step: 0.45, seconds: 47 },
					{ title: 'F Mayor', notes: [349.23, 440, 523.25, 698.46], step: 0.6, seconds: 58, explicit: true }
				]
			}
		]
	}
];
const LISTENER = { email: 'pendengar@nada.test', name: 'Pendengar Contoh' };

const work = mkdtempSync(path.join(tmpdir(), 'nada-seed-'));

async function call(method, route, { token, body } = {}) {
	const response = await fetch(`${API}${route}`, {
		method,
		headers: { ...(body ? { 'Content-Type': 'application/json' } : {}), ...(token ? { Authorization: `Bearer ${token}` } : {}) },
		body: body ? JSON.stringify(body) : undefined
	});
	const text = await response.text();
	const data = text ? JSON.parse(text) : null;
	if (!response.ok) throw Object.assign(new Error(`${method} ${route}: ${response.status} ${data?.error?.code ?? ''}`), { code: data?.error?.code });
	return data;
}

async function account({ email, name }) {
	try {
		return await call('POST', '/v1/auth/login', { body: { email, password: PASSWORD } });
	} catch (err) {
		if (err.code !== 'invalid_credentials') throw err;
		return call('POST', '/v1/auth/register', { body: { email, password: PASSWORD, name } });
	}
}

function ffmpeg(args, file) {
	execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', ...args, file]);
	return file;
}

/** Nada petik berurutan: setiap not mulai dari fase nol dan meluruh, jadi tidak ada bunyi klik. */
function synth(track, file) {
	const { notes, step } = track;
	const cycle = notes.length * step;
	const pitch = notes.reduceRight((rest, f, i) => (rest === null ? `${f}` : `if(lt(mod(t,${cycle}),${((i + 1) * step).toFixed(3)}),${f},${rest})`), null);
	const voice = (detune) =>
		`0.32*sin(2*PI*(${pitch})*${detune}*mod(t,${step}))*exp(-4*mod(t,${step}))+0.12*sin(4*PI*(${pitch})*mod(t,${step}))*exp(-7*mod(t,${step}))+0.07*sin(2*PI*${notes[0] / 2}*t)`;
	return ffmpeg(['-f', 'lavfi', '-i', `aevalsrc=exprs='${voice(1)}|${voice(1.003)}':s=44100:d=${track.seconds}`, '-af', 'afade=t=out:st=' + (track.seconds - 2) + ':d=2'], file);
}

async function upload(token, kind, contentType, file) {
	const bytes = readFileSync(file);
	const ticket = await call('POST', '/v1/artist/uploads', { token, body: { kind, contentType, fileName: path.basename(file), sizeBytes: bytes.length } });
	const response = await fetch(ticket.url, { method: ticket.method, headers: ticket.headers, body: bytes });
	if (!response.ok) throw new Error(`unggah ${file} gagal: ${response.status}`);
	return ticket.uploadId;
}

const tracks = [];
for (const artist of ARTISTS) {
	const session = await account(artist);
	const token = session.tokens.accessToken;
	if (!session.user.artistId) await call('POST', '/v1/artist/profile', { token, body: { name: artist.name, bio: artist.bio } });
	const existing = await call('GET', '/v1/artist/releases', { token });
	for (const release of artist.releases) {
		const found = existing.find((r) => r.title === release.title);
		if (found) {
			console.log(`[contoh] "${release.title}" sudah ada`);
			tracks.push(...found.tracks.map((t) => ({ id: t.id, token })));
			continue;
		}
		const cover = ffmpeg(['-f', 'lavfi', '-i', `gradients=s=1000x1000:c0=${release.colors[0]}:c1=${release.colors[1]}:x0=0:y0=0:x1=1000:y1=1000`, '-frames:v', '1'], path.join(work, 'sampul.png'));
		const coverUploadId = await upload(token, 'artwork', 'image/png', cover);
		const inputs = [];
		for (const [i, track] of release.tracks.entries()) {
			const file = synth(track, path.join(work, `${i}.flac`));
			inputs.push({ title: track.title, audioUploadId: await upload(token, 'audio', 'audio/flac', file), explicit: !!track.explicit });
		}
		const created = await call('POST', '/v1/artist/releases', {
			token,
			body: { title: release.title, albumType: release.albumType, releaseAt: new Date(Date.now() - release.daysAgo * 864e5).toISOString(), coverUploadId, tracks: inputs, rightsConfirmed: true }
		});
		tracks.push(...created.tracks.map((t) => ({ id: t.id, token })));
		console.log(`[contoh] "${release.title}" diunggah, ${created.tracks.length} lagu`);
	}
}

console.log('[contoh] menunggu worker selesai transcoding...');
const live = [];
for (const { id } of tracks) {
	for (let i = 0; ; i++) {
		const track = await call('GET', `/v1/tracks/${id}`).catch(() => null);
		if (track) {
			live.push(track);
			break;
		}
		if (i > 90) throw new Error(`lagu ${id} belum tayang; pastikan worker berjalan`);
		await new Promise((r) => setTimeout(r, 1000));
	}
}

const listener = await account(LISTENER);
const token = listener.tokens.accessToken;
for (const track of live.slice(0, 4)) await call('PUT', `/v1/me/likes/${track.id}`, { token });
await call('PUT', `/v1/me/albums/${live[0].album.id}`, { token });
const mine = await call('GET', '/v1/playlists', { token });
if (!mine.length) {
	const playlist = await call('POST', '/v1/playlists', { token, body: { title: 'Nada contoh favorit', description: 'Playlist contoh untuk pengembangan.', isPublic: true } });
	await call('POST', `/v1/playlists/${playlist.id}/tracks`, { token, body: { trackIds: live.slice(0, 5).map((t) => t.id) } });
}
// Riwayat putar tersebar tujuh hari terakhir agar grafik statistik terisi.
for (let day = 6; day >= 0; day--) {
	for (const [i, track] of live.entries()) {
		for (let n = 0; n < ((day + i) % 3) + 1; n++) {
			const startedAt = new Date(Date.now() - day * 864e5 - (n + 1) * 36e5).toISOString();
			await call('POST', `/v1/tracks/${track.id}/plays`, { token, body: { playedMs: Math.min(track.durationMs ?? 40000, 45000), platform: 'web', startedAt } });
		}
	}
}
rmSync(work, { recursive: true, force: true });
console.log(`[contoh] selesai: ${live.length} lagu tayang.`);
console.log(`[contoh] akun (kata sandi ${PASSWORD}): ${[LISTENER, ...ARTISTS].map((a) => a.email).join(', ')}`);
