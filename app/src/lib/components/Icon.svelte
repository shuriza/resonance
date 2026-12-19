<script lang="ts" module>
	// Set ikon sendiri: garis 1.8 px dengan ujung kotak dan sambungan siku, senada dengan motif sudut
	// terpotong. Ikon selalu dekoratif (aria-hidden); nama aksesibel ada di tombol yang memuatnya.
	const paths = {
		play: '<path d="M7 4.5v15l12.5-7.5z" fill="currentColor" stroke="none"/>',
		pause: '<path d="M6.5 4.5h4v15h-4zM13.5 4.5h4v15h-4z" fill="currentColor" stroke="none"/>',
		next: '<path d="M5 5v14l10-7z" fill="currentColor" stroke="none"/><path d="M18.5 5v14"/>',
		prev: '<path d="M19 5v14L9 12z" fill="currentColor" stroke="none"/><path d="M5.5 5v14"/>',
		shuffle: '<path d="M3 7h4l10 10h4M3 17h4l3-3M14 10l3-3h4M18 4l3 3-3 3M18 14l3 3-3 3"/>',
		repeat: '<path d="M4 11V8h14l-3-3M20 13v3H6l3 3M15 5l3 3-3 3M9 13l-3 3 3 3"/>',
		repeatOne: '<path d="M4 11V8h14M20 13v3H6M15 5l3 3-3 3M9 13l-3 3 3 3"/><path d="M11.5 10.5l1.5-1v5.5" stroke-width="1.6"/>',
		volume: '<path d="M4 9h4l5-4v14l-5-4H4z"/><path d="M16.5 9a4 4 0 010 6M19 6.5a7.5 7.5 0 010 11"/>',
		volumeLow: '<path d="M4 9h4l5-4v14l-5-4H4z"/><path d="M16.5 9a4 4 0 010 6"/>',
		mute: '<path d="M4 9h4l5-4v14l-5-4H4z"/><path d="M16 9l5 6M21 9l-5 6"/>',
		queue: '<path d="M3 6h12M3 11h12M3 16h7"/><path d="M14 14.5v6l5-3z" fill="currentColor" stroke="none"/>',
		heart: '<path d="M12 20l-8-8V7.5L7.5 4h3L12 5.5 13.5 4h3L20 7.5V12z"/>',
		heartFill: '<path d="M12 20l-8-8V7.5L7.5 4h3L12 5.5 13.5 4h3L20 7.5V12z" fill="currentColor"/>',
		plus: '<path d="M12 4v16M4 12h16"/>',
		search: '<path d="M10.5 4a6.5 6.5 0 110 13 6.5 6.5 0 010-13zM15.5 15.5L20 20"/>',
		home: '<path d="M4 10.5L12 4l8 6.5V20h-5.5v-6h-5v6H4z"/>',
		library: '<path d="M4 4h3v16H4zM10 4h3v16h-3zM15.5 5.5l2.9-.8 3.6 14.6-2.9.8z"/>',
		folder: '<path d="M3 6h6l2 2h10v11H3z"/>',
		upload: '<path d="M12 15V4M7.5 8.5L12 4l4.5 4.5M4 15v5h16v-5"/>',
		download: '<path d="M12 4v11M7.5 10.5L12 15l4.5-4.5M4 15v5h16v-5"/>',
		settings:
			'<path d="M12 3l1.6 2.6 3-.6.6 3 2.6 1.6L18.2 12l1.6 2.4-2.6 1.6-.6 3-3-.6L12 21l-1.6-2.6-3 .6-.6-3-2.6-1.6L5.8 12 4.2 9.6 6.8 8l.6-3 3 .6z"/><path d="M12 9.5l2.5 2.5-2.5 2.5L9.5 12z"/>',
		user: '<path d="M12 4a4 4 0 110 8 4 4 0 010-8zM4.5 20c.8-4 3.8-6 7.5-6s6.7 2 7.5 6"/>',
		close: '<path d="M6 6l12 12M18 6L6 18"/>',
		more: '<path d="M5 10.5l1.5 1.5L5 13.5 3.5 12zM12 10.5l1.5 1.5-1.5 1.5-1.5-1.5zM19 10.5l1.5 1.5-1.5 1.5-1.5-1.5z" fill="currentColor"/>',
		check: '<path d="M4.5 12.5l5 5 10-11"/>',
		chevronLeft: '<path d="M14.5 5.5L8 12l6.5 6.5"/>',
		chevronRight: '<path d="M9.5 5.5L16 12l-6.5 6.5"/>',
		chevronDown: '<path d="M5.5 9.5L12 16l6.5-6.5"/>',
		chevronUp: '<path d="M5.5 14.5L12 8l6.5 6.5"/>',
		devices: '<path d="M3 5h13v10H3zM7 19h5M9.5 15v4"/><path d="M17 9h4v11h-4z"/>',
		trash: '<path d="M4.5 7h15M9.5 7V4h5v3M6.5 7l1 13h9l1-13M10.5 11v5M13.5 11v5"/>',
		flag: '<path d="M5 21V4h11l-2 4 2 4H5"/>',
		lyrics: '<path d="M4 6h10M4 10h16M4 14h16M4 18h9"/><path d="M17 4.5l2.5 1.5" />',
		expand: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>',
		collapse: '<path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5"/>',
		note: '<path d="M9 18V5l11-2v13"/><path d="M6 15.5a3 3 0 103 3M17 13.5a3 3 0 103 3"/>',
		arrowUp: '<path d="M12 20V5M6 11l6-6 6 6"/>',
		arrowDown: '<path d="M12 4v15M6 13l6 6 6-6"/>',
		logout: '<path d="M10 4H4v16h6M15 8l4 4-4 4M19 12H9"/>',
		disc: '<path d="M12 3.5a8.5 8.5 0 110 17 8.5 8.5 0 010-17z"/><path d="M12 10.5a1.5 1.5 0 110 3 1.5 1.5 0 010-3z" fill="currentColor"/>',
		mic: '<path d="M9 4h6v9H9zM5.5 11a6.5 6.5 0 0013 0M12 17.5V21M8.5 21h7"/>',
		chart: '<path d="M4 20h16M6 16v-5M10 16V7M14 16v-7M18 16V4"/>',
		shield: '<path d="M12 3.5l7.5 3v6c0 4-3.2 7-7.5 8.5C7.7 19.5 4.5 16.5 4.5 12.5v-6z"/><path d="M9 12l2.2 2.2L15.5 10"/>',
		refresh: '<path d="M19.5 8A8 8 0 006 6.3L4 8.5M4.5 16A8 8 0 0018 17.7l2-2.2"/><path d="M4 4v4.5h4.5M20 20v-4.5h-4.5"/>',
		wave: '<path d="M4 10v4M8 6v12M12 3v18M16 7v10M20 10v4"/>',
		globe:
			'<path d="M12 3.5a8.5 8.5 0 110 17 8.5 8.5 0 010-17zM3.5 12h17M12 3.5c2.5 2.5 3.5 5.3 3.5 8.5s-1 6-3.5 8.5c-2.5-2.5-3.5-5.3-3.5-8.5s1-6 3.5-8.5z"/>',
		image: '<path d="M3.5 5h17v14h-17z"/><path d="M3.5 16l5-5 4 4 2.5-2.5 5.5 5.5"/><path d="M15.5 8.5h1v1h-1z" fill="currentColor"/>',
		alert: '<path d="M12 3.5l9 16h-18z"/><path d="M12 9.5v4.5M12 16.5v.5"/>',
		info: '<path d="M12 3.5a8.5 8.5 0 110 17 8.5 8.5 0 010-17z"/><path d="M12 11v5.5M12 7.5v.5"/>',
		queueNext: '<path d="M3 6h14M3 11h7M3 16h7"/><path d="M14 10.5v8l6-4z" fill="currentColor" stroke="none"/>',
		playlistAdd: '<path d="M3 6h14M3 11h14M3 16h7M17 14v7M13.5 17.5h7"/>',
		radio:
			'<path d="M12 10l2 2-2 2-2-2z" fill="currentColor" stroke="none"/><path d="M8 8a5.7 5.7 0 000 8M16 8a5.7 5.7 0 010 8M5 5a9.9 9.9 0 000 14M19 5a9.9 9.9 0 010 14"/>',
		preview: '<path d="M4 14v-2a8 8 0 0116 0v2M4 14h3v6H4zM17 14h3v6h-3z"/>',
		share: '<path d="M12 15V4M8 7.5L12 4l4 3.5M6.5 11H4.5v9h15v-9h-2"/>',
		bookmark: '<path d="M6 4h12v16l-6-4.5L6 20z"/>',
		bookmarkFill: '<path d="M6 4h12v16l-6-4.5L6 20z" fill="currentColor"/>',
		history: '<path d="M4.5 8.5A8.5 8.5 0 113.5 12"/><path d="M4 4v4.5h4.5M12 7.5V12l3 2"/>',
		link: '<path d="M10 14l4-4M8.5 11L6 13.5a3.6 3.6 0 005 5l2.5-2.5M15.5 13l2.5-2.5a3.6 3.6 0 00-5-5L10.5 8"/>',
		pip: '<path d="M3.5 5h17v14h-17z"/><path d="M11.5 11.5h6v4.5h-6z" fill="currentColor" stroke="none"/>',
		float: '<path d="M9 4h11v9H9z"/><path d="M5.5 10.5H4V20h11.5v-3.5"/>',
		speed: '<path d="M5 18a9 9 0 1114 0M12 14l4-5"/>',
		moon: '<path d="M19.5 14.5A7.8 7.8 0 019.5 4.5a7.8 7.8 0 1010 10z"/>',
		keyboard: '<path d="M3 6.5h18v11H3zM8 14h8M6.5 10.2h.6M10 10.2h.6M13.5 10.2h.6M17 10.2h.6"/>',
		panel: '<path d="M3.5 5h17v14h-17zM14.5 5v14"/>',
		drag: '<path d="M8 5h2v2H8zM14 5h2v2h-2zM8 11h2v2H8zM14 11h2v2h-2zM8 17h2v2H8zM14 17h2v2h-2z" fill="currentColor" stroke="none"/>',
		external: '<path d="M14 4h6v6M20 4l-9 9M18 13.5V20H4V6h6.5"/>',
		corners: '<path d="M4 10V4h6M20 14v6h-6M9 9l6 6"/>',
		tune: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><path d="M13 4.5h4v5h-4zM7 14.5h4v5H7z"/>'
	} as const;

	export type IconName = keyof typeof paths;
</script>

<script lang="ts">
	let { name, size = 20, class: className = '' }: { name: IconName; size?: number; class?: string } = $props();
</script>

<svg
	class={className}
	width={size}
	height={size}
	viewBox="0 0 24 24"
	fill="none"
	stroke="currentColor"
	stroke-width="1.8"
	stroke-linecap="square"
	stroke-linejoin="miter"
	aria-hidden="true"
	focusable="false"
>
	{@html paths[name]}
</svg>
