package music.banu

import android.app.Application

class BanuApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        // Parse the catalog that ships in the APK once, at process start, so a
        // tap never waits on I/O.
        BanuApi.init(applicationContext)
    }
}
