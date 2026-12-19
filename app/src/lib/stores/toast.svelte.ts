export interface Toast {
	id: number;
	message: string;
	kind: 'info' | 'error';
	action?: { label: string; run: () => void };
}

class ToastStore {
	items = $state<Toast[]>([]);
	#next = 1;

	show(message: string, options: { kind?: Toast['kind']; action?: Toast['action']; timeout?: number } = {}) {
		const toast: Toast = { id: this.#next++, message, kind: options.kind ?? 'info', action: options.action };
		this.items = [...this.items.slice(-3), toast];
		setTimeout(() => this.dismiss(toast.id), options.timeout ?? (toast.action ? 7000 : 4500));
	}

	error(message: string, action?: Toast['action']) {
		this.show(message, { kind: 'error', action });
	}

	dismiss(id: number) {
		this.items = this.items.filter((t) => t.id !== id);
	}
}

export const toasts = new ToastStore();
