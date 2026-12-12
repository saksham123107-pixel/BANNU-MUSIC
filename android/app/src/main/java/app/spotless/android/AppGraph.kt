package app.justmusic.android

import android.content.Context
import app.justmusic.android.net.AuthInterceptor
import app.justmusic.android.net.ServerStore
import app.justmusic.android.net.SharedCookieJar
import app.justmusic.android.net.JustMusicApi
import app.justmusic.android.net.WebViewCookieSource
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient

/** App-wide objects shared by the activity and the playback service (same process). */
class AppGraph(context: Context) {
    val serverStore = ServerStore(context)

    /** Kept in memory so OkHttp callbacks and the player read it without suspending. */
    @Volatile var origin: String? = runBlocking { serverStore.origin.first() }
        private set

    private val authLostFlow = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    val authLost: SharedFlow<Unit> = authLostFlow

    /** For work that must finish even when the screen or service that started it goes away. */
    val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    val http: OkHttpClient = OkHttpClient.Builder()
        .cookieJar(SharedCookieJar(WebViewCookieSource()))
        .addInterceptor(AuthInterceptor { authLostFlow.tryEmit(Unit) })
        .build()

    val api = JustMusicApi(http) { origin }

    suspend fun setOrigin(value: String?) {
        serverStore.set(value)
        origin = value
    }
}
