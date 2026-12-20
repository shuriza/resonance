import { untrack } from 'svelte';

/** Tempat bingkai video YouTube bisa ditampilkan, dari yang paling diutamakan. */
export type SlotName = 'full' | 'float' | 'panel' | 'dock';

const ORDER: SlotName[] = ['full', 'float', 'panel'];

/** Bingkai YouTube akan dimuat ulang bila dipindah di dalam halaman. Karena itu ia tetap di satu tempat
 * (`VideoStage`) dan hanya digeser menutupi salah satu tempat kosong yang didaftarkan di sini. */
class StageStore {
	#slots = new Map<HTMLElement, SlotName>();
	/** Naik setiap kali tempatnya bertambah atau berkurang. */
	version = $state(0);

	/** Dipasang di elemen kosong yang disediakan untuk video: `{@attach stage.slot('panel')}`. */
	slot(name: SlotName) {
		return (node: HTMLElement) => {
			this.#slots.set(node, name);
			untrack(() => this.version++);
			return () => {
				this.#slots.delete(node);
				untrack(() => this.version++);
			};
		};
	}

	/** Tempat terbaik yang sedang terlihat, beserta letaknya di layar. */
	best(order: readonly SlotName[] = ORDER): { name: SlotName; rect: DOMRect } | null {
		for (const name of order) {
			for (const [node, slot] of this.#slots) {
				if (slot !== name) continue;
				const rect = node.getBoundingClientRect();
				if (rect.width >= 200 && rect.height >= 200) return { name, rect };
			}
		}
		return null;
	}
}

export const stage = new StageStore();
