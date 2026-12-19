import { defineParams } from '@sveltejs/kit/params';

const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

export const params = defineParams({
	/** Rilis musisi di server Nada memakai UUID; ID YouTube Music bentuknya selalu lain. */
	uuid: (param) => (UUID.test(param) ? param : undefined),
	pustaka: (param) => (['favorit', 'disukai', 'tersimpan', 'riwayat', 'statistik'].includes(param) ? param : undefined)
});
