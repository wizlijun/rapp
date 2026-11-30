package com.rapphub.rapp

import android.app.Application
import io.flutter.plugin.common.BinaryMessenger

/** The wx build (`rapp.speech=wx`): the WeChat offline model ([SpeechHostWx]). */
fun speechHost(app: Application, messenger: BinaryMessenger, host: AndroidHost): Speech =
    SpeechHostWx(app, messenger, host)
