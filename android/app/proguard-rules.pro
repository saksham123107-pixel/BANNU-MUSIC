# Keep kotlinx.serialization generated serializers for our models.
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.**

-keepclassmembers class music.banu.** {
    *** Companion;
}
-keepclasseswithmembers class music.banu.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class music.banu.**$$serializer { *; }

# Media3
-keep class androidx.media3.** { *; }
-dontwarn androidx.media3.**

# OkHttp
-dontwarn okhttp3.**
-dontwarn okio.**
