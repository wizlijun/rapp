package com.rapphub.rapp

import android.app.Application
import io.flutter.plugin.common.BinaryMessenger

/** The default official build (`rapp.speech=wx`): WeChat offline model with automatic fallback to system recognizer. */
fun speechHost(app: Application, messenger: BinaryMessenger, host: AndroidHost): Speech =
    SpeechHostAuto(app, messenger, host)
