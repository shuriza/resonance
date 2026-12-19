<script lang="ts">
	// Memanggil `onVisible` setiap kali ujung daftar mendekati layar, untuk memuat halaman berikutnya.
	// `key` yang berubah membuatnya diperiksa lagi walau ujungnya masih terlihat.
	let { onVisible, key }: { onVisible: () => void; key: unknown } = $props();

	let node: HTMLElement | undefined = $state();

	$effect(() => {
		void key;
		if (!node) return;
		const observer = new IntersectionObserver((entries) => entries.some((e) => e.isIntersecting) && onVisible(), { rootMargin: '600px' });
		observer.observe(node);
		return () => observer.disconnect();
	});
</script>

<div bind:this={node} class="h-px" aria-hidden="true"></div>
