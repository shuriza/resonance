package id.nada.media

import android.content.Context
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import androidx.media3.exoplayer.hls.HlsDataSourceFactory
import java.io.File

/** Potongan audio yang pernah diputar disimpan, supaya memutar ulang lagu tidak memakai data lagi. */
@OptIn(UnstableApi::class)
internal object MediaCache {
    private const val MAX_BYTES = 256L * 1024 * 1024
    private var cache: SimpleCache? = null

    fun dataSources(context: Context): HlsDataSourceFactory {
        val app = context.applicationContext
        val http = DefaultHttpDataSource.Factory().setConnectTimeoutMs(10_000).setReadTimeoutMs(15_000)
        val store = cache ?: SimpleCache(
            File(app.cacheDir, "audio"),
            LeastRecentlyUsedCacheEvictor(MAX_BYTES),
            StandaloneDatabaseProvider(app)
        ).also { cache = it }
        val cached = CacheDataSource.Factory()
            .setCache(store)
            .setUpstreamDataSourceFactory(http)
            .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
            // Tanda tangan di query berubah setiap kali diminta, berkasnya tidak.
            .setCacheKeyFactory { spec -> spec.uri.buildUpon().clearQuery().build().toString() }
        // Playlist tidak disimpan karena memuat URL bertanda tangan yang kedaluwarsa.
        return HlsDataSourceFactory { type ->
            if (type == C.DATA_TYPE_MEDIA || type == C.DATA_TYPE_MEDIA_INITIALIZATION) cached.createDataSource()
            else http.createDataSource()
        }
    }
}
