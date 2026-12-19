import camellya from '#lib/assets/themes/camellya.webp';
import camellyaThumb from '#lib/assets/themes/camellya-kecil.webp';
import camellyaPlayingThumb from '#lib/assets/themes/camellya-playing-kecil.webp';
import camellyaPlaying from '#lib/assets/themes/camellya-playing.webp';
import changli from '#lib/assets/themes/changli.webp';
import changliThumb from '#lib/assets/themes/changli-kecil.webp';
import changliPlayingThumb from '#lib/assets/themes/changli-playing-kecil.webp';
import changliPlaying from '#lib/assets/themes/changli-playing.webp';
import chisa from '#lib/assets/themes/chisa.webp';
import chisaThumb from '#lib/assets/themes/chisa-kecil.webp';
import chisaPortrait from '#lib/assets/themes/chisa-portrait.webp';
import chisaPortraitThumb from '#lib/assets/themes/chisa-portrait-kecil.webp';
import jinhsi from '#lib/assets/themes/jinhsi.webp';
import jinhsiThumb from '#lib/assets/themes/jinhsi-kecil.webp';
import jinhsiPlayingThumb from '#lib/assets/themes/jinhsi-playing-kecil.webp';
import jinhsiPlaying from '#lib/assets/themes/jinhsi-playing.webp';
import shorekeeper from '#lib/assets/themes/shorekeeper.webp';
import shorekeeperThumb from '#lib/assets/themes/shorekeeper-kecil.webp';
import shorekeeperPlayingThumb from '#lib/assets/themes/shorekeeper-playing-kecil.webp';
import shorekeeperPlaying from '#lib/assets/themes/shorekeeper-playing.webp';
import type { Character, CharacterScene } from '#lib/stores/characters.svelte.ts';

const widescreen = 16 / 9;
const chisaStation: CharacterScene = { focus: { x: 0.8, y: 0.39 }, ratio: widescreen, image: chisa, thumb: chisaThumb };
const chisaArt: CharacterScene = {
	focus: { x: 0.54, y: 0.2 },
	ratio: 1000 / 1399,
	credit: 'Ruzhai',
	creditUrl: 'https://www.pixiv.net/en/artworks/131630794',
	image: chisaPortrait,
	thumb: chisaPortraitThumb
};

const themes: (Omit<Character, 'own' | 'ratio'> & { ratio?: number })[] = [
	{
		id: 'wuwa-shorekeeper',
		name: 'The Shorekeeper',
		concept: 'character.midnightTide',
		accent: '#7f9cff',
		focus: { x: 0.73, y: 0.39 },
		referenceUrl: 'https://www.zerochan.net/4357213',
		image: shorekeeper,
		thumb: shorekeeperThumb,
		playing: { image: shorekeeperPlaying, thumb: shorekeeperPlayingThumb, ratio: widescreen, focus: { x: 0.77, y: 0.55 } }
	},
	{
		id: 'wuwa-jinhsi',
		name: 'Jinhsi',
		concept: 'character.jadeSummits',
		accent: '#5cc8c2',
		focus: { x: 0.8, y: 0.41 },
		referenceUrl: 'https://www.zerochan.net/4206497',
		image: jinhsi,
		thumb: jinhsiThumb,
		playing: { image: jinhsiPlaying, thumb: jinhsiPlayingThumb, ratio: widescreen, focus: { x: 0.77, y: 0.43 } }
	},
	{
		id: 'wuwa-changli',
		name: 'Changli',
		concept: 'character.amberEmbers',
		accent: '#ff9a4d',
		focus: { x: 0.73, y: 0.37 },
		referenceUrl: 'https://www.zerochan.net/4252148',
		image: changli,
		thumb: changliThumb,
		playing: { image: changliPlaying, thumb: changliPlayingThumb, ratio: widescreen, focus: { x: 0.74, y: 0.4 } }
	},
	{
		id: 'wuwa-camellya',
		name: 'Camellya',
		concept: 'character.crimsonGarden',
		accent: '#e26183',
		focus: { x: 0.75, y: 0.47 },
		referenceUrl: 'https://www.zerochan.net/4357000',
		image: camellya,
		thumb: camellyaThumb,
		playing: { image: camellyaPlaying, thumb: camellyaPlayingThumb, ratio: widescreen, focus: { x: 0.8, y: 0.43 } }
	},
	{
		id: 'wuwa-chisa',
		name: 'Chisa',
		concept: 'character.scarletThread',
		accent: '#df3b44',
		referenceUrl: 'https://www.zerochan.net/4520705',
		...chisaStation,
		playing: chisaArt
	},
	{
		id: 'wuwa-chisa-portrait',
		name: 'Chisa',
		concept: 'character.portrait',
		accent: '#df3b44',
		...chisaArt,
		playing: chisaStation
	}
];

export const presets: Character[] = themes.map(({ ratio = widescreen, ...theme }) => ({ ...theme, own: false, ratio }));
