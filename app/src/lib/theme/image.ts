// Menyiapkan gambar pilihan pengguna di browser: diperkecil, diubah ke WebP, dan diambil warna
// khasnya. Berkas asli tidak pernah dikirim ke server.

import { dominantColor } from './color.ts';

const MAX_SIDE = 2560;
const THUMB_SIDE = 480;
export const MAX_IMAGE_BYTES = 25 * 1024 * 1024;

export interface PreparedImage {
	image: Blob;
	thumb: Blob;
	/** Lebar dibagi tinggi. */
	ratio: number;
	accent: string;
}

/** `code` memakai kunci yang sama dengan galat API supaya bisa diterjemahkan `errorText`. */
export class ImageError extends Error {
	constructor(public code: 'unsupported_type' | 'file_too_large' | 'storage_full') {
		super(code);
	}
}

function draw(source: ImageBitmap, side: number): HTMLCanvasElement {
	const scale = Math.min(1, side / Math.max(source.width, source.height));
	const canvas = document.createElement('canvas');
	canvas.width = Math.max(1, Math.round(source.width * scale));
	canvas.height = Math.max(1, Math.round(source.height * scale));
	const context = canvas.getContext('2d');
	if (!context) throw new ImageError('unsupported_type');
	context.imageSmoothingQuality = 'high';
	context.drawImage(source, 0, 0, canvas.width, canvas.height);
	return canvas;
}

function encode(canvas: HTMLCanvasElement, quality: number): Promise<Blob> {
	return new Promise((resolve, reject) =>
		canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new ImageError('unsupported_type'))), 'image/webp', quality)
	);
}

export async function prepareImage(file: File): Promise<PreparedImage> {
	if (file.size > MAX_IMAGE_BYTES) throw new ImageError('file_too_large');
	const source = await createImageBitmap(file).catch(() => {
		throw new ImageError('unsupported_type');
	});
	try {
		const tiny = draw(source, 96);
		const pixels = tiny.getContext('2d')!.getImageData(0, 0, tiny.width, tiny.height).data;
		const [image, thumb] = await Promise.all([encode(draw(source, MAX_SIDE), 0.86), encode(draw(source, THUMB_SIDE), 0.8)]);
		return { image, thumb, ratio: source.width / source.height, accent: dominantColor(pixels) };
	} finally {
		source.close();
	}
}
