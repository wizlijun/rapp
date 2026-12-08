// Adapted from voicekey (https://github.com/J3n5en/voicekey), src/android/app/src/main/java/j3/voicekey/Recorder.kt at commit 65bb5cff8929b84e45b0dc31d04d105e7c36e64c. Copyright 2026 J3n5en. Licensed under the Apache License, Version 2.0 (licenses/voicekey-APACHE-2.0.txt).
// Changed: renamed, thread `rapp-mic`, the all-zeros check only logs (no callback), English messages, `alive`.
package com.rapphub.rapp

import android.annotation.SuppressLint
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.util.Log
import kotlin.concurrent.thread
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.sqrt

/**
 * 16 kHz mono floats, 20 ms a frame. [onPcm] and [onLevel] run on the `rapp-mic` thread. The constructor throws
 * when the microphone cannot be opened.
 */
@SuppressLint("MissingPermission")
class XasrRecorder(
    private val onPcm: (FloatArray, Int) -> Unit,
    private val onLevel: (Float) -> Unit,
) {
    @Volatile private var running = true
    private val rec: AudioRecord
    private val worker: Thread

    init {
        val min = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_FLOAT)
        rec = AudioRecord(
            MediaRecorder.AudioSource.VOICE_RECOGNITION, RATE, AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_FLOAT, max(min, FRAME * 4 * 16),
        )
        if (rec.state != AudioRecord.STATE_INITIALIZED) {
            rec.release()
            error("microphone failed to initialize")
        }
        rec.startRecording()
        if (rec.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
            rec.release()
            error("microphone is busy")
        }
        worker = thread(name = "rapp-mic") { loop() }
    }

    private fun loop() {
        val buf = FloatArray(FRAME)
        var frames = 0
        var heard = false
        while (running) {
            val n = rec.read(buf, 0, FRAME, AudioRecord.READ_BLOCKING)
            if (n < 0) break
            if (n == 0 || !running) continue
            onPcm(buf, n)
            onLevel(level(buf, n))
            // The system hands a background app only zeros; a real microphone never does.
            if (!heard && frames < 50) {
                heard = (0 until n).any { buf[it] != 0f }
                if (++frames == 50 && !heard) Log.i("rapp", "voice xasr: recording is all zeros")
            }
        }
    }

    /** Still reading: not stopped, and the microphone has not failed under it. */
    val alive: Boolean get() = running && worker.isAlive

    fun stop() {
        running = false
        runCatching { rec.stop() }
        worker.join(500)
        rec.release()
    }

    companion object {
        const val RATE = 16000
        const val FRAME = 320

        /** As voicekey crates/core audio::level: -50 dB..-10 dB mapped to 0..1. */
        fun level(buf: FloatArray, n: Int): Float {
            var sum = 0f
            for (i in 0 until n) sum += buf[i] * buf[i]
            val db = 20 * log10(max(sqrt(sum / n), 1e-6f))
            return ((db + 50) / 40).coerceIn(0f, 1f)
        }
    }
}
