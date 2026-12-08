/* BANU MUSIC — Android state holder.
 *
 * Single source of truth for the UI. Catalog work is a coroutine that updates a
 * StateFlow, so Compose re-renders only the affected part of the screen. The
 * catalog is local (bundled in the APK), so "loading" is a few milliseconds.
 */
package music.banu

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

data class UiState(
    val loading: Boolean = true,
    val error: String? = null,
    val home: Home = Home(),
    val browse: Browse = Browse(),
    val results: SearchResult? = null,
    val query: String = "",
    val queue: List<Track> = emptyList(),
    val index: Int = 0,
    val now: Track? = null,
    val playing: Boolean = false,
    val liked: Set<String> = emptySet(),
    val library: List<Track> = emptyList(),
    val playlists: List<Playlist> = emptyList(),
    val me: Me? = null,
    val latencyMs: Long = 0,
    val lastActionMs: Long = 0,
)

class BanuViewModel : ViewModel() {
    private val _state = MutableStateFlow(UiState())
    val state: StateFlow<UiState> = _state.asStateFlow()

    private var searchJob: Job? = null
    private var playerQueueSet = false

    init {
        refresh()
    }

    fun refresh() {
        viewModelScope.launch {
            _state.value = _state.value.copy(loading = true, error = null)
            val t0 = System.currentTimeMillis()
            runCatching {
                val home = BanuApi.home()
                val browse = BanuApi.browse()
                home to browse
            }.onSuccess { (home, browse) ->
                val liked = home.rows.flatMap { it.tracks }.filter { it.liked }.map { it.id }.toSet()
                _state.value = _state.value.copy(
                    loading = false,
                    home = home,
                    browse = browse,
                    liked = _state.value.liked + liked,
                    latencyMs = System.currentTimeMillis() - t0,
                )
                if (BanuApi.token != null) loadAccount()
            }.onFailure {
                _state.value = _state.value.copy(
                    loading = false,
                    error = it.message ?: "Couldn't load the catalog",
                )
            }
        }
    }

    fun onQueryChange(q: String) {
        _state.value = _state.value.copy(query = q)
        searchJob?.cancel()
        if (q.isBlank()) {
            _state.value = _state.value.copy(results = null)
            return
        }
        searchJob = viewModelScope.launch {
            delay(40) // debounce: let the index answer once per pause
            val t0 = System.currentTimeMillis()
            runCatching { BanuApi.search(q) }
                .onSuccess {
                    _state.value = _state.value.copy(
                        results = it,
                        latencyMs = System.currentTimeMillis() - t0,
                    )
                }
        }
    }

    fun loadAccount() {
        viewModelScope.launch {
            runCatching {
                val me = BanuApi.me()
                val lib = BanuApi.library()
                val playlists = BanuApi.playlists()
                Triple(me, lib, playlists)
            }.onSuccess { (me, lib, playlists) ->
                _state.value = _state.value.copy(
                    me = me,
                    library = lib.likedTracks,
                    playlists = playlists,
                    liked = _state.value.liked + lib.likedTracks.map { it.id },
                )
            }
        }
    }

    /** Start playback of [tracks] from [start]. */
    fun play(tracks: List<Track>, start: Int = 0, context: String = "android") {
        if (tracks.isEmpty()) return
        val t0 = System.currentTimeMillis()
        val index = start.coerceIn(0, tracks.lastIndex)
        _state.value = _state.value.copy(
            queue = tracks,
            index = index,
            now = tracks[index],
            playing = true,
            lastActionMs = System.currentTimeMillis() - t0,
        )
        PlayerService.play(tracks, index)
        viewModelScope.launch {
            runCatching { BanuApi.setQueue(tracks, index) }
            runCatching { BanuApi.recordPlay(tracks[index].id, tracks[index].durationMs) }
        }
    }

    fun togglePlay() {
        val playing = !_state.value.playing
        _state.value = _state.value.copy(playing = playing)
        PlayerService.setPlaying(playing)
        viewModelScope.launch { runCatching { BanuApi.setPlaying(playing) } }
    }

    fun next() {
        val s = _state.value
        if (s.queue.isEmpty()) return
        val i = (s.index + 1) % s.queue.size
        _state.value = s.copy(index = i, now = s.queue[i])
        PlayerService.skipTo(i)
        viewModelScope.launch {
            runCatching { BanuApi.recordPlay(s.queue[i].id, s.queue[i].durationMs) }
        }
    }

    fun previous() {
        val s = _state.value
        if (s.queue.isEmpty()) return
        val i = if (s.index > 0) s.index - 1 else s.queue.lastIndex
        _state.value = s.copy(index = i, now = s.queue[i])
        PlayerService.skipTo(i)
    }

    fun like(track: Track) {
        if (BanuApi.token == null) return
        val liked = track.id !in _state.value.liked
        _state.value = _state.value.copy(
            liked = if (liked) _state.value.liked + track.id else _state.value.liked - track.id,
        )
        viewModelScope.launch {
            runCatching { BanuApi.setLike(track.id, liked) }.onFailure {
                // revert on failure
                _state.value = _state.value.copy(
                    liked = if (liked) _state.value.liked - track.id else _state.value.liked + track.id,
                )
            }
        }
    }

    fun createPlaylist(name: String, onDone: (Playlist?) -> Unit) {
        viewModelScope.launch {
            runCatching { BanuApi.createPlaylist(name) }
                .onSuccess {
                    _state.value = _state.value.copy(playlists = _state.value.playlists + it)
                    onDone(it)
                }
                .onFailure { onDone(null) }
        }
    }

    /** Open a playlist and play it from the top. */
    fun playPlaylist(playlist: Playlist) {
        viewModelScope.launch {
            runCatching { BanuApi.playlist(playlist.id) }.onSuccess { page ->
                if (page.tracks.isEmpty()) {
                    _state.value = _state.value.copy(error = "\"${playlist.name}\" is empty — add songs from a track menu.")
                } else {
                    play(page.tracks, 0)
                    _state.value = _state.value.copy(error = null)
                }
            }.onFailure {
                _state.value = _state.value.copy(error = "Could not open playlist")
            }
        }
    }

    fun addToPlaylist(playlist: Playlist, track: Track) {
        viewModelScope.launch {
            runCatching { BanuApi.addToPlaylist(playlist.id, track.id) }.onSuccess { updated ->
                _state.value = _state.value.copy(
                    playlists = _state.value.playlists.map {
                        if (it.id == updated.id) it.copy(trackCount = updated.tracks.size) else it
                    },
                )
            }
        }
    }
}
