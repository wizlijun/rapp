package com.rapphub.rapp_rime

/// librime through `librapp_rime.so` (src/main/cpp/rime_jni.cc). Strings that may hold any Unicode come back as
/// UTF-8 bytes: JNI's modified UTF-8 mangles characters outside the BMP.
internal object RimeNative {
  init {
    System.loadLibrary("rapp_rime")
  }

  @JvmStatic external fun version(): String

  /// setup (first time only), initialize and start_maintenance(full check). [join] waits for the deploy.
  @JvmStatic external fun start(shared: String, user: String, log: String, distributionVersion: String)

  @JvmStatic external fun join()

  /// librime said deploy/failure since the last [start].
  @JvmStatic external fun deployFailed(): Boolean

  @JvmStatic external fun createSession(): Long

  /// Destroys [session] (when not 0), then finalizes.
  @JvmStatic external fun stop(session: Long)

  @JvmStatic external fun processKey(session: Long, keysym: Int, mask: Int): Boolean

  @JvmStatic external fun input(session: Long): ByteArray

  @JvmStatic external fun getAscii(session: Long): Boolean

  @JvmStatic external fun setAscii(session: Long, on: Boolean)

  @JvmStatic external fun clear(session: Long)

  @JvmStatic external fun select(session: Long, index: Int)

  @JvmStatic external fun page(session: Long, next: Boolean)

  /// The pending commit, the composition and the menu, as UTF-8 JSON.
  @JvmStatic external fun update(session: Long): ByteArray
}
