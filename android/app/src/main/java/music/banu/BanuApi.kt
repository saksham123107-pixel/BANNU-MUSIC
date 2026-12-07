/* BANU MUSIC — Android: networking + models.
 *
 * The phone app is a first-class client of the same Rust API as the PC app, so
 * search ranking, the queue and the library are identical on both platforms.
 */
package music.banu

import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.net.URLEncoder
import java.util.concurrent.TimeUnit

/* ───────── models ───────── */

@Serializable
data class Track(
    val id: String,
    val title: String,
    val artist: String,
    val album: String = "",
    val durationMs: Long = 0,
    val genre: String = "",
    val cover: String = "",
    val audio: String? = null,
    val liked: Boolean = false,
    val plays: Long = 0,
)

@Serializable
data class HomeRow(val title: String, val kind: String = "", val tracks: List<Track> = emptyList())

@Serializable
data class Album(
    val id: String,
    val title: String,
    val artist: String,
    val year: Int = 0,
    val cover: String = "",
    val trackCount: Int = 0,
    val tracks: List<String> = emptyList(),
)

@Serializable
data class Artist(
    val id: String,
    val name: String,
    val monthlyListeners: Long = 0,
    val cover: String = "",
    val genres: List<String> = emptyList(),
)

@Serializable
data class Home(
    val greeting: String = "",
    val rows: List<HomeRow> = emptyList(),
    val albums: List<Album> = emptyList(),
    val artists: List<Artist> = emptyList(),
)

@Serializable
data class SearchResult(
    val query: String = "",
    val tracks: List<Track> = emptyList(),
    val albums: List<Album> = emptyList(),
    val artists: List<Artist> = emptyList(),
    val top: Track? = null,
)

@Serializable
data class Genre(val name: String, val count: Int = 0, val cover: String = "")

@Serializable
data class Browse(val genres: List<Genre> = emptyList(), val languages: List<Genre> = emptyList())

@Serializable
data class AlbumPage(val album: Album, val tracks: List<Track> = emptyList())

@Serializable
data class ArtistPage(
    val artist: Artist,
    val topTracks: List<Track> = emptyList(),
    val albums: List<Album> = emptyList(),
)

@Serializable
data class QueueState(
    val trackIds: List<String> = emptyList(),
    val index: Int = 0,
    val playing: Boolean = false,
    val tracks: List<Track> = emptyList(),
)

@Serializable
data class Playlist(
    val id: String,
    val name: String,
    val description: String = "",
    val trackCount: Int = 0,
    val cover: String = "",
    val tracks: List<Track> = emptyList(),
)

@Serializable
data class Token(val token: String)

@Serializable
data class Me(val id: String = "", val email: String = "", val name: String = "", val token: String = "")

@Serializable
data class Liked(val trackId: String, val liked: Boolean)

@Serializable
data class Library(
    val likedTracks: List<Track> = emptyList(),
    val playlists: List<Playlist> = emptyList(),
)

@Serializable
private data class LoginBody(val email: String, val password: String, val name: String? = null)
@Serializable
private data class QueueBody(val trackIds: List<String>, val index: Int, val context: String)
@Serializable
private data class LikeBody(val liked: Boolean)
@Serializable
private data class PlayBody(val trackId: String, val ms: Long)
@Serializable
private data class NewPlaylistBody(val name: String)
@Serializable
private data class PlaylistTrackBody(val playlistId: String, val action: String, val trackId: String)

/* ───────── client ───────── */

object BanuApi {
    /**
     * Where the engine lives.
     *  • Android emulator → 10.0.2.2 is the host machine's localhost.
     *  • Real phone → set this to your PC's LAN address, e.g. http://192.168.1.7:8080
     *  • Public → https://music.yourdomain.com
     */
    var base: String = "http://10.0.2.2:8080"

    private val client = OkHttpClient.Builder()
        .connectTimeout(4, TimeUnit.SECONDS)
        .readTimeout(12, TimeUnit.SECONDS)
        .callTimeout(20, TimeUnit.SECONDS)
        .retryOnConnectionFailure(true)
        .build()

    private val json = Json {
        ignoreUnknownKeys = true
        explicitNulls = false
    }
    private val JSON_TYPE = "application/json; charset=utf-8".toMediaType()

    private lateinit var prefs: SharedPreferences

    var token: String? = null
        private set

    fun init(context: Context) {
        prefs = context.getSharedPreferences("banu", Context.MODE_PRIVATE)
        token = prefs.getString("token", null)
        prefs.getString("base", null)?.let { base = it }
    }

    fun setBase(url: String) {
        base = url.trimEnd('/')
        if (::prefs.isInitialized) prefs.edit().putString("base", base).apply()
    }

    fun setToken(value: String?) {
        token = value
        if (::prefs.isInitialized) prefs.edit().putString("token", value).apply()
    }

    fun absolute(path: String?): String {
        if (path.isNullOrBlank()) return ""
        return if (path.startsWith("http")) path else base + path
    }

    private fun request(method: String, path: String, body: String? = null): String {
        val builder = Request.Builder().url(base + path).header("Accept", "application/json")
        token?.let { builder.header("Authorization", "Bearer $it") }
        when (method) {
            "GET" -> builder.get()
            "POST" -> builder.post((body ?: "{}").toRequestBody(JSON_TYPE))
            "DELETE" -> builder.delete()
            else -> builder.method(method, (body ?: "{}").toRequestBody(JSON_TYPE))
        }
        client.newCall(builder.build()).execute().use { res ->
            val text = res.body?.string().orEmpty()
            if (!res.isSuccessful) {
                val msg = Regex("\"error\"\\s*:\\s*\"([^\"]+)\"")
                    .find(text)?.groupValues?.getOrNull(1) ?: "HTTP ${res.code}"
                throw BanuException(msg, res.code)
            }
            return text
        }
    }

    private suspend fun <T> get(path: String, parse: (String) -> T): T =
        withContext(Dispatchers.IO) { parse(request("GET", path)) }

    private suspend fun <T> post(path: String, body: String, parse: (String) -> T): T =
        withContext(Dispatchers.IO) { parse(request("POST", path, body)) }

    // ── browse ──
    suspend fun home(): Home = get("/api/home") { json.decodeFromString(it) }

    suspend fun browse(): Browse = get("/api/browse") { json.decodeFromString(it) }

    suspend fun search(q: String): SearchResult =
        get("/api/search?q=" + URLEncoder.encode(q, "UTF-8") + "&limit=30") { json.decodeFromString(it) }

    suspend fun album(id: String): AlbumPage =
        get("/api/album/" + URLEncoder.encode(id, "UTF-8")) { json.decodeFromString(it) }

    suspend fun artist(id: String): ArtistPage =
        get("/api/artist/" + URLEncoder.encode(id, "UTF-8")) { json.decodeFromString(it) }

    suspend fun genre(name: String): HomeRow =
        get("/api/genre/" + URLEncoder.encode(name, "UTF-8")) { json.decodeFromString(it) }

    // ── auth ──
    suspend fun login(email: String, password: String): String {
        val body = json.encodeToString(LoginBody.serializer(), LoginBody(email, password))
        val token = post("/api/auth/login", body) { json.decodeFromString<Token>(it).token }
        setToken(token)
        return token
    }

    suspend fun signup(email: String, password: String, name: String): String {
        val body = json.encodeToString(LoginBody.serializer(), LoginBody(email, password, name))
        val token = post("/api/auth/signup", body) { json.decodeFromString<Token>(it).token }
        setToken(token)
        return token
    }

    suspend fun me(): Me = get("/api/auth/me") { json.decodeFromString(it) }

    // ── library ──
    suspend fun library(): Library = get("/api/me/library") { json.decodeFromString(it) }

    suspend fun recent(): List<Track> =
        get("/api/me/recent") { json.decodeFromString<HomeRow>(it).tracks }

    suspend fun playlists(): List<Playlist> = get("/api/playlists") { json.decodeFromString(it) }

    suspend fun playlist(id: String): Playlist =
        get("/api/playlist?id=" + URLEncoder.encode(id, "UTF-8")) { json.decodeFromString(it) }

    suspend fun createPlaylist(name: String): Playlist {
        val body = json.encodeToString(NewPlaylistBody.serializer(), NewPlaylistBody(name))
        return post("/api/playlists", body) { json.decodeFromString(it) }.let { playlist(it.id) }
    }

    suspend fun addToPlaylist(playlistId: String, trackId: String): Playlist {
        val body = json.encodeToString(
            PlaylistTrackBody.serializer(),
            PlaylistTrackBody(playlistId, "add", trackId),
        )
        return post("/api/playlist/tracks", body) { json.decodeFromString(it) }
    }

    suspend fun setLike(trackId: String, liked: Boolean): Boolean {
        val body = json.encodeToString(LikeBody.serializer(), LikeBody(liked))
        return post("/api/like/" + URLEncoder.encode(trackId, "UTF-8"), body) {
            json.decodeFromString<Liked>(it).liked
        }
    }

    suspend fun recordPlay(trackId: String, ms: Long) {
        val body = json.encodeToString(PlayBody.serializer(), PlayBody(trackId, ms))
        post("/api/me/play", body) { it }
    }

    // ── queue (shared with the PC app) ──
    suspend fun setQueue(tracks: List<Track>, index: Int): QueueState {
        val body = json.encodeToString(
            QueueBody.serializer(),
            QueueBody(tracks.map { it.id }, index, "android"),
        )
        return post("/api/queue", body) { json.decodeFromString(it) }
    }

    suspend fun setPlaying(playing: Boolean) {
        post("/api/queue/play", """{"playing":$playing}""") { it }
    }
}

class BanuException(message: String, val status: Int = 0) : Exception(message)
