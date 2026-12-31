package com.rapphub.rapp

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.util.Log
import android.view.Gravity
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.MediaController
import android.widget.VideoView
import java.io.File

/**
 * A video of the app's own (a preview, a file got from a device) played in rApp, as iOS plays it in its preview (android-parity:
 * here it went to another app, and with none there was nothing). The system's player: a VideoView with its controls, on black;
 * back leaves. One it cannot play goes to another app as before.
 */
class VideoActivity : Activity() {
    companion object {
        const val PATH = "path"
    }

    private var video: VideoView? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val path = intent.getStringExtra(PATH)
        if (path == null || !File(path).isFile) return finish()
        val v = VideoView(this)
        val box = FrameLayout(this).apply { setBackgroundColor(Color.BLACK) }
        box.addView(v, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER))
        setContentView(box)
        val controls = MediaController(this)
        controls.setAnchorView(v)
        v.setMediaController(controls)
        v.setOnPreparedListener {
            v.start()
            controls.show()
        }
        // Played to the end: the controls stay, to play it again.
        v.setOnCompletionListener { controls.show(0) }
        v.setOnErrorListener { _, what, _ ->
            Log.w("rapp", "video: the player could not play it ($what)")
            elsewhere(path)
            true
        }
        v.setVideoPath(path)
        video = v
    }

    /** Another app plays [path], as before this player; with none, it just goes. */
    private fun elsewhere(path: String) {
        try {
            val file = File(path)
            val view = Intent(Intent.ACTION_VIEW).setDataAndType(Files.uriFor(this, path), Files.mime(file))
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            if (view.resolveActivity(packageManager) != null) startActivity(view)
        } catch (e: Exception) {
            Log.w("rapp", "video elsewhere: " + e.javaClass.simpleName)
        }
        finish()
    }

    override fun onPause() {
        video?.pause()
        super.onPause()
    }
}

/** Whether a file of [mime] plays in rApp's own player ([VideoActivity]): videos. */
internal fun playsInApp(mime: String): Boolean = mime.startsWith("video/")
