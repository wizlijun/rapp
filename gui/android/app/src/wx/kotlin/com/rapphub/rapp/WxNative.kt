// Adapted from voicekey (https://github.com/J3n5en/voicekey), src/android/app/src/main/java/j3/voicekey/Native.kt at commit 65bb5cff8929b84e45b0dc31d04d105e7c36e64c. Copyright 2026 J3n5en. Licensed under the Apache License, Version 2.0 (licenses/voicekey-APACHE-2.0.txt).
// Changed: only the offline-model calls, as rust/android-speech-wx exports them; no init block (SpeechHostWx loads the library after its dotprod check).
package com.rapphub.rapp

import androidx.annotation.Keep

/**
 * rust/android-speech-wx. The library is not loaded here: [SpeechHostWx] calls `System.loadLibrary("rapp_speech_wx")`
 * itself, and only on a CPU with dotprod. Never call `push`/`finish` after `free`, nor `free` twice; `push` trusts `n`.
 */
@Keep
object WxNative {
    const val PARTIAL = 0
    const val FINAL = 1

    /** Ends the session; no FINAL follows. */
    const val ERROR = 2

    /**
     * Called on the Rust worker thread, possibly after `free`: drop events of a press that is over. Only Rust calls
     * `onEvent` (by name, `(ILjava/lang/String;)V`), so it is kept from R8 in a minified build.
     */
    @Keep
    fun interface Listener {
        fun onEvent(kind: Int, text: String)
    }

    /** Loads the model in [dir] (cached per dir); null on success, else the reason; throws if the reason cannot be returned. Blocks. */
    @JvmStatic external fun prepare(dir: String): String?

    /** Starts one recognition; 0 on failure. */
    @JvmStatic external fun start(dir: String, listener: Listener): Long

    /** 16 kHz mono floats; [n] no larger than [pcm]'s length. */
    @JvmStatic external fun push(h: Long, pcm: FloatArray, n: Int)

    /** No more audio: the worker emits FINAL. */
    @JvmStatic external fun finish(h: Long)

    /** Finishes first when needed and releases the handle, once. */
    @JvmStatic external fun free(h: Long)

    /** Whether [dir] is there (unpacking renames it in whole). */
    @JvmStatic external fun ready(dir: String): Boolean

    /** Unpacks the downloaded speech pack [apk] into [dir]; null on success, else the reason; throws if the reason cannot be returned. */
    @JvmStatic external fun unpack(apk: String, dir: String): String?

    /** URL, size in bytes and MD5, one per line; throws if the string cannot be made. */
    @JvmStatic external fun info(): String
}
