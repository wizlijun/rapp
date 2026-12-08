package com.rapphub.rapp

import android.app.Application
import io.flutter.plugin.common.BinaryMessenger

/** The default official build (`rapp.speech=xasr`): the X-ASR offline model once downloaded, the system recognizer until then. */
fun speechHost(app: Application, messenger: BinaryMessenger, host: AndroidHost): Speech =
    SpeechHostAuto(app, messenger, host)
