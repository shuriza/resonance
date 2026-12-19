// Laporan galat antarmuka ke Sentry, hanya bila VITE_SENTRY_DSN diisi saat build. Tanpa DSN, pustakanya
// tidak pernah diunduh. Laporan tidak memuat identitas pengguna, dan query URL dibuang karena bisa
// berisi kata pencarian atau kode masuk.

type Sentry = typeof import('@sentry/browser');

const dsn: string | undefined = import.meta.env.VITE_SENTRY_DSN;
let sentry: Promise<Sentry> | null = null;

const withoutQuery = (url: string | undefined) => url?.split(/[?#]/)[0];

export function initErrorReporting() {
	if (!dsn) return;
	sentry = import('@sentry/browser').then((module) => {
		module.init({
			dsn,
			environment: import.meta.env.MODE,
			dataCollection: { userInfo: false, cookies: false, httpHeaders: false, httpBodies: [], urlQueryParams: false },
			beforeSend(event) {
				delete event.user;
				if (event.request) event.request = { url: withoutQuery(event.request.url) };
				return event;
			},
			beforeBreadcrumb(breadcrumb) {
				const data = breadcrumb.data;
				for (const key of ['url', 'from', 'to']) if (data && typeof data[key] === 'string') data[key] = withoutQuery(data[key]);
				return breadcrumb;
			}
		});
		return module;
	});
}

export function reportError(error: unknown) {
	void sentry?.then((module) => module.captureException(error));
}
