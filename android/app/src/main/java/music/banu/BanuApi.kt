/* BANU MUSIC — Android: networking, models and a tiny HTTP client.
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
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

/* ───────── models (mirror the Rust API exactly) ───────── */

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
    val created: String = "",
)

@Serializable
data class PlaylistPage(
    val id: String,
    val name: String,
    val description: String = "",
    val tracks: List<Track> = emptyList(),
)

@Serializable
data class Token(val token: String)

@Serializable
data class Me(val id: String = "", val email: String = "", val name: String = "", val token: String = "")

@Serializable
data class Liked(val trackId: String, val liked: Boolean)

@Serializable
data class LibraryPage(
    val likedTracks: List<Track> = emptyList(),
    val playlists: List<Playlist> = emptyList(),
)

@Serializable
data class RecentPage(val tracks: List<Track> = emptyList())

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

class BanuException(message: String, val status: Int = 0) : Exception(message)

/* ───────── client ───────── */

object BanuApi {
    /**
     * Where the engine lives.
     *  • Android emulator → 10.0.2.2 is the host machine's localhost.
     *  • Real phone → set this to your PC's LAN address, e.g. http://192.168.1.7:8080
     *  • Public → https://music.yourdomain.com
     */
    @Volatile
    var base: String = "http://10.0.2.2:8080"

    @Volatile
    var token: String? = null
        private set

    private val json = Json {
        ignoreUnknownKeys = true
        explicitNulls = false
    }

    private var prefs: SharedPreferences? = null

    fun init(context: Context) {
        val p = context.getSharedPreferences("banu", Context.MODE_PRIVATE)
        prefs = p
        token = p.getString("token", null)
        p.getString("base", null)?.let { base = it }
    }

    /** Point the app at a different engine (LAN IP, tunnel, production). */
    fun useServer(url: String) {
        base = url.trimEnd('/')
        prefs?.edit()?.putString("base", base)?.apply()
    }

    fun useToken(value: String?) {
        token = value
        prefs?.edit()?.putString("token", value)?.apply()
    }

    /** Turn an API path ("/api/cover/x") into an absolute URL. */
    fun absolute(path: String?): String {
        if (path.isNullOrBlank()) return ""
        return if (path.startsWith("http")) path else base + path
    }

    /** Blocking request; always call from Dispatchers.IO. */
    private fun request(method: String, path: String, body: String? = null): String {
        val url = URL(base + path)
        val conn = url.openConnection() as HttpURLConnection
        try {
            conn.requestMethod = method
            conn.connectTimeout = 4000
            conn.readTimeout = 12000
            conn.setRequestProperty("Accept", "application/json")
            token?.let { conn.setRequestProperty("Authorization", "Bearer $it") }
            if (body != null) {
                conn.doOutput = true
                conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
            if (code !in 200..299) {
                val message = Regex("\"error\"\\s*:\\s*\"([^\"]+)\"")
                    .find(text)?.groupValues?.getOrNull(1)
                    ?: "HTTP $code"
                throw BanuException(message, code)
            }
            return text
        } finally {
            conn.disconnect()
        }
    }

    private suspend fun <T> get(path: String, parse: (String) -> T): T =
        withContext(Dispatchers.IO) { parse(request("GET", path)) }

    private suspend fun <T> post(path: String, body: String, parse: (String) -> T): T =
        withContext(Dispatchers.IO) { parse(request("POST", path, body)) }

    // ── browse ──
    suspend fun home(): Home = get("/api/home") { json.decodeFromString<Home>(it) }

    suspend fun browse(): Browse = get("/api/browse") { json.decodeFromString<Browse>(it) }

    suspend fun search(q: String): SearchResult =
        get("/api/search?q=" + URLEncoder.encode(q, "UTF-8") + "&limit=30") {
            json.decodeFromString<SearchResult>(it)
        }

    suspend fun album(id: String): AlbumPage =
        get("/api/album/" + URLEncoder.encode(id, "UTF-8")) { json.decodeFromString<AlbumPage>(it) }

    suspend fun artist(id: String): ArtistPage =
        get("/api/artist/" + URLEncoder.encode(id, "UTF-8")) { json.decodeFromString<ArtistPage>(it) }

    suspend fun genre(name: String): HomeRow =
        get("/api/genre/" + URLEncoder.encode(name, "UTF-8")) { json.decodeFromString<HomeRow>(it) }

    // ── auth ──
    suspend fun login(email: String, password: String): String {
        val body = json.encodeToString(LoginBody.serializer(), LoginBody(email, password))
        val token: String = post("/api/auth/login", body) { json.decodeFromString<Token>(it).token }
        useToken(token)
        return token
    }

    suspend fun signup(email: String, password: String, name: String): String {
        val body = json.encodeToString(LoginBody.serializer(), LoginBody(email, password, name))
        val token: String = post("/api/auth/signup", body) { json.decodeFromString<Token>(it).token }
        useToken(token)
        return token
    }

    suspend fun me(): Me = get("/api/auth/me") { json.decodeFromString<Me>(it) }

    // ── library ──
    suspend fun library(): LibraryPage = get("/api/me/library") { json.decodeFromString<LibraryPage>(it) }

    suspend fun recent(): List<Track> = get("/api/me/recent") { json.decodeFromString<RecentPage>(it).tracks }

    suspend fun playlists(): List<Playlist> = get("/api/playlists") { json.decodeFromString<List<Playlist>>(it) }

    suspend fun playlist(id: String): PlaylistPage =
        get("/api/playlist?id=" + URLEncoder.encode(id, "UTF-8")) { json.decodeFromString<PlaylistPage>(it) }

    suspend fun createPlaylist(name: String): Playlist {
        val body = json.encodeToString(NewPlaylistBody.serializer(), NewPlaylistBody(name))
        // POST /api/playlists answers {"id":..,"name":..}; reuse Playlist with defaults.
        return post("/api/playlists", body) {
            val created = json.decodeFromString<Playlist>(it)
            Playlist(id = created.id, name = created.name)
        }
    }

    suspend fun addToPlaylist(playlistId: String, trackId: String): PlaylistPage {
        val body = json.encodeToString(
            PlaylistTrackBody.serializer(),
            PlaylistTrackBody(playlistId, "add", trackId),
        )
        return post("/api/playlist/tracks", body) { json.decodeFromString<PlaylistPage>(it) }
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
        return post("/api/queue", body) { json.decodeFromString<QueueState>(it) }
    }

    suspend fun setPlaying(playing: Boolean) {
        post("/api/queue/play", """{"playing":$playing}""") { it }
    }
}
