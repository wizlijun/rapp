package com.rapphub.rapp

import android.app.Activity

/**
 * The `rapp/speech` engine as [RappApplication] and [MainActivity] see it. Which engine is built in is chosen at
 * compile time: `speechHost(...)` in src/system/kotlin (the system recognizer, [SpeechHost]) or src/xasr/kotlin
 * (the X-ASR offline model), picked by the Gradle property `rapp.speech`. Only one of the two is compiled.
 */
interface Speech {
    /** From MainActivity.onCreate: the permission prompt goes through this window. */
    fun attach(a: Activity)

    fun detach(a: Activity)

    /** From MainActivity.onRequestPermissionsResult. */
    fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray)

    /** From MainActivity.onPause. */
    fun interrupt()
}
