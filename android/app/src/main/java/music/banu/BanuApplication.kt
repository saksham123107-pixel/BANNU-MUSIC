package music.banu

import android.app.Application

class BanuApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        // One shared OkHttp client for the whole process: connection reuse is
        // the single biggest latency win (no TCP handshake per tap).
        BanuApi.init(applicationContext)
    }
}
