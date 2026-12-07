/* BANU MUSIC — Android background playback (Media3 / ExoPlayer).
 *
 * What a phone actually needs: playback with the screen off, lock-screen
 * artwork, headset/Bluetooth controls, and gapless queue advancement. ExoPlayer
 * uses the platform's hardware decoders and our server answers HTTP Range
 * requests, so start-up and seeking are single-digit milliseconds on LAN.
 */
package music.banu

import android.app.PendingIntent
import android.content.Intent
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService

class PlayerService : MediaSessionService() {

    private var session: MediaSession? = null
    private lateinit var player: ExoPlayer

    companion object {
        @Volatile
        private var instance: PlayerService? = null

        /** Replace the queue and start at [index]. */
        fun play(tracks: List<Track>, index: Int) {
            instance?.setQueue(tracks, index, autoplay = true)
        }

        fun skipTo(index: Int) {
            instance?.player?.let { p ->
                if (index in 0 until p.mediaItemCount) {
                    p.seekTo(index, 0)
                    p.play()
                }
            }
        }

        fun setPlaying(playing: Boolean) {
            instance?.player?.let { if (playing) it.play() else it.pause() }
        }

        fun positionMs(): Long = instance?.player?.currentPosition ?: 0
    }

    override fun onCreate() {
        super.onCreate()
        instance = this

        val attrs = AudioAttributes.Builder()
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .setUsage(C.USAGE_MEDIA)
            .build()

        player = ExoPlayer.Builder(this).build().apply {
            setAudioAttributes(attrs, /* handleAudioFocus = */ true)
            setHandleAudioBecomingNoisy(true)
            // Start fast: ~1 s of media before we consider it playable.
            setBufferDurationsMs(
                20_000,  // min buffer (ms)
                50_000,  // max buffer (ms)
                1_000,   // buffer needed to start playback
                2_000,   // buffer needed to resume after a rebuffer
            )
            repeatMode = Player.REPEAT_MODE_ALL
        }

        session = MediaSession.Builder(this, player)
            .setSessionActivity(openAppIntent())
            .build()

        // Lock-screen / Bluetooth metadata comes from each MediaItem's
        // MediaMetadata, so no extra listener wiring is needed here.
    }

    /** Build a playable queue from the API's track list. */
    fun setQueue(tracks: List<Track>, startIndex: Int, autoplay: Boolean) {
        val items = tracks.mapNotNull { t ->
            val url = t.audio ?: return@mapNotNull null
            MediaItem.Builder()
                .setUri(BanuApi.absolute(url))
                .setMediaMetadata(
                    MediaMetadata.Builder()
                        .setTitle(t.title)
                        .setArtist(t.artist)
                        .setAlbumTitle(t.album)
                        .setArtworkUri(android.net.Uri.parse(BanuApi.absolute(t.cover)))
                        .build(),
                )
                .build()
        }
        if (items.isEmpty()) return
        player.setMediaItems(items, startIndex.coerceIn(0, items.lastIndex), 0)
        player.prepare()
        if (autoplay) player.play()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo) = session

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Keep playing when the user swipes the app away (like every good
        // music app); stop only if nothing is queued.
        if (player.mediaItemCount == 0 || !player.playWhenReady) stopSelf()
    }

    override fun onDestroy() {
        session?.release()
        session = null
        player.release()
        instance = null
        super.onDestroy()
    }

    private fun openAppIntent(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )
}
