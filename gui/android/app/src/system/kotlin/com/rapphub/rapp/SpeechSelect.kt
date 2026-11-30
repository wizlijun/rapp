package com.rapphub.rapp

import android.app.Activity
import android.app.Application
import io.flutter.plugin.common.BinaryMessenger

/** The default build: the system recognizer ([SpeechHost], unchanged). */
fun speechHost(app: Application, messenger: BinaryMessenger, host: AndroidHost): Speech {
    val s = SpeechHost(app, messenger, host)
    return object : Speech {
        override fun attach(a: Activity) = s.attach(a)

        override fun detach(a: Activity) = s.detach(a)

        override fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray) =
            s.onRequestPermissionsResult(requestCode, grantResults)

        override fun interrupt() = s.interrupt()
    }
}
