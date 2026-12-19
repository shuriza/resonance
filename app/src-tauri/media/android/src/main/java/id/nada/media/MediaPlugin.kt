package id.nada.media

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.graphics.Color
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.HttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import com.google.common.util.concurrent.ListenableFuture

@InvokeArg
class ListenArgs {
    lateinit var channel: Channel
}

@InvokeArg
class ItemArgs {
    var token: Long = 0
    lateinit var url: String
    var title: String = ""
    var artist: String = ""
    var album: String? = null
    var artworkUrl: String? = null
    var durationMs: Long? = null

    @OptIn(UnstableApi::class)
    fun toMediaItem(): MediaItem {
        val metadata = MediaMetadata.Builder()
            .setTitle(title)
            .setArtist(artist)
            .setAlbumTitle(album)
            .setArtworkUri(artworkUrl?.let(Uri::parse))
            .setDurationMs(durationMs)
            .setIsPlayable(true)
            .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
            .build()
        return MediaItem.Builder()
            .setMediaId(token.toString())
            .setUri(url)
            .setMimeType(MimeTypes.APPLICATION_M3U8)
            .setMediaMetadata(metadata)
            .build()
    }
}

@InvokeArg
class LoadArgs {
    lateinit var item: ItemArgs
    var startMs: Long = 0
    var autoplay: Boolean = true
}

@InvokeArg
class NextArgs {
    var item: ItemArgs? = null
}

@InvokeArg
class SkipArgs {
    var autoplay: Boolean = true
}

@InvokeArg
class SeekArgs {
    var positionMs: Long = 0
}

@InvokeArg
class BarsArgs {
    var dark: Boolean = true
}

@TauriPlugin
class MediaPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun listen(invoke: Invoke) {
        Playback.channel = invoke.parseArgs(ListenArgs::class.java).channel
        invoke.resolve()
    }

    @Command
    fun load(invoke: Invoke) {
        val args = invoke.parseArgs(LoadArgs::class.java)
        run(invoke) {
            setMediaItem(args.item.toMediaItem(), args.startMs)
            playWhenReady = args.autoplay
            prepare()
        }
    }

    @Command
    fun setNext(invoke: Invoke) {
        val next = invoke.parseArgs(NextArgs::class.java).item
        run(invoke) {
            val index = currentMediaItemIndex
            if (mediaItemCount > index + 1) removeMediaItems(index + 1, mediaItemCount)
            if (index > 0) removeMediaItems(0, index)
            next?.let { addMediaItem(it.toMediaItem()) }
        }
    }

    @Command
    fun skipToNext(invoke: Invoke) {
        val autoplay = invoke.parseArgs(SkipArgs::class.java).autoplay
        run(invoke) {
            seekToNextMediaItem()
            playWhenReady = autoplay
        }
    }

    @Command
    fun play(invoke: Invoke) = run(invoke) { play() }

    @Command
    fun pause(invoke: Invoke) = run(invoke) { pause() }

    @Command
    fun seek(invoke: Invoke) {
        val position = invoke.parseArgs(SeekArgs::class.java).positionMs
        run(invoke) { seekTo(position) }
    }

    @Command
    fun stop(invoke: Invoke) = run(invoke) { Playback.clear() }

    /** Warna latar sama dengan `--bg` di layout.css. */
    @Command
    fun setDarkBars(invoke: Invoke) {
        val dark = invoke.parseArgs(BarsArgs::class.java).dark
        activity.runOnUiThread {
            val root = activity.window.decorView
            root.setBackgroundColor(Color.parseColor(if (dark) "#0B0E14" else "#F3F0E8"))
            WindowCompat.getInsetsController(activity.window, root).apply {
                isAppearanceLightStatusBars = !dark
                isAppearanceLightNavigationBars = !dark
            }
        }
        invoke.resolve()
    }

    /** Perintah langsung dijawab; hasilnya terlihat dari laporan status. */
    private fun run(invoke: Invoke, action: ExoPlayer.() -> Unit) {
        Playback.withPlayer(activity.applicationContext, action)
        invoke.resolve()
    }
}

/** Keadaan bersama antara plugin (milik activity) dan layanan (hidup lebih lama dari activity). */
@OptIn(UnstableApi::class)
internal object Playback {
    @Volatile
    var channel: Channel? = null

    private val main = Handler(Looper.getMainLooper())
    private var player: ExoPlayer? = null
    private var connection: ListenableFuture<MediaController>? = null
    private var error: String? = null

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (events.contains(Player.EVENT_PLAYER_ERROR)) error = player.playerError?.let(::describe)
            else if (player.playbackState != Player.STATE_IDLE) error = null
            reportState()
        }
    }

    private val ticker = object : Runnable {
        override fun run() {
            if (player?.isPlaying == true) reportState()
            main.postDelayed(this, 1000)
        }
    }

    fun attach(created: ExoPlayer) {
        player = created
        created.addListener(listener)
        main.post(ticker)
    }

    fun detach() {
        main.removeCallbacks(ticker)
        player?.removeListener(listener)
        player = null
        connection?.let(MediaController::releaseFuture)
        connection = null
    }

    fun clear() {
        player?.run {
            stop()
            clearMediaItems()
        }
    }

    /**
     * Jalankan `action` di thread utama, setelah layanan pemutar hidup. MediaController hanya dipakai
     * untuk menghidupkan dan mengikat layanannya; perintah langsung ke pemutar karena satu proses.
     */
    fun withPlayer(context: Context, action: ExoPlayer.() -> Unit) {
        main.post {
            player?.let { return@post it.action() }
            val pending = connection ?: MediaController.Builder(
                context,
                SessionToken(context, ComponentName(context, PlaybackService::class.java))
            ).buildAsync().also { connection = it }
            pending.addListener({ player?.action() }, ContextCompat.getMainExecutor(context))
        }
    }

    fun report(type: String) {
        channel?.sendObject(mapOf("type" to type))
    }

    private fun reportState() {
        val current = player ?: return
        channel?.sendObject(
            mapOf(
                "type" to "state",
                "token" to (current.currentMediaItem?.mediaId?.toLongOrNull() ?: 0L),
                // Dihentikan sementara oleh panggilan telepon atau aplikasi lain dihitung sebagai jeda.
                "playing" to (current.playWhenReady && current.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE),
                "buffering" to (current.playbackState == Player.STATE_BUFFERING),
                "ended" to (current.playbackState == Player.STATE_ENDED),
                "positionMs" to current.currentPosition.coerceAtLeast(0),
                "durationMs" to current.duration.takeIf { it != C.TIME_UNSET },
                "error" to error
            )
        )
    }

    private fun describe(failure: PlaybackException): String {
        val status = generateSequence(failure.cause) { it.cause }
            .filterIsInstance<HttpDataSource.InvalidResponseCodeException>()
            .firstOrNull()?.responseCode
        return when {
            // URL bertanda tangan sudah habis masa berlakunya; Rust meminta yang baru.
            status == 401 || status == 403 || status == 410 -> "expired"
            status != null -> "stream_unavailable"
            failure.errorCode in 2000..2999 -> "network"
            failure.errorCode in 3000..4999 -> "unsupported_format"
            else -> "stream_unavailable"
        }
    }
}
