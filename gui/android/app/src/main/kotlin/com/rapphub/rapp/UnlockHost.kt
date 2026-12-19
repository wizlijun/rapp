package com.rapphub.rapp

import android.app.Application
import android.os.Handler
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import org.json.JSONObject
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import java.util.concurrent.Executors
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The `rapp/unlock` channel, same methods, arguments and error codes as gui/macos/Runner/UnlockPlugin.swift.
 * The password is sealed with an AES-GCM key in the AndroidKeyStore (alias [ALIAS], no user authentication);
 * the ciphertext lives in filesDir/rapp-unlock/<SHA-256 of the device id>.bin as 12-byte IV, then ciphertext
 * and tag. Work runs on one background thread; each result is answered once, on the main thread.
 */
class UnlockHost(private val app: Application, messenger: BinaryMessenger) {
    private val channel = MethodChannel(messenger, "rapp/unlock")
    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    init {
        channel.setMethodCallHandler(::handle)
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        if (call.method == "forgetAll") {
            worker.execute {
                try {
                    forgetAll()
                    main.post { result.success(null) }
                } catch (e: Exception) {
                    Log.w("rapp", "unlock forgetAll failed: ${e.javaClass.simpleName}")
                    main.post { result.error("keystore", words(R.string.unlock_keystore), null) }
                }
            }
            return
        }
        if (call.method != "read" && call.method != "save" && call.method != "forget") {
            result.notImplemented()
            return
        }
        val device = call.argument<String>("device")
        if (device.isNullOrEmpty()) {
            result.error("bad_args", words(R.string.unlock_bad_device), null)
            return
        }
        val method = call.method
        val password = call.argument<String>("password")
        val auto = call.argument<Boolean>("auto")
        if (method == "save" && (password == null || password.toByteArray(Charsets.UTF_8).size > 1024 || auto == null)) {
            result.error("bad_args", words(R.string.unlock_bad_password), null)
            return
        }
        worker.execute {
            try {
                val value: Any? = when (method) {
                    "read" -> read(device)
                    "save" -> { save(device, password!!, auto!!); null }
                    else -> { forget(device); null }
                }
                main.post { result.success(value) }
            } catch (e: Exception) {
                // Never the password, only the failing step.
                Log.w("rapp", "unlock $method failed: ${e.javaClass.simpleName}")
                main.post { result.error("keystore", words(R.string.unlock_keystore), null) }
            }
        }
    }

    /** An error's message, in the app's language; the code stays the same in every language. */
    private fun words(id: Int) = AppLanguage.string(app, id)

    private fun dir() = File(app.filesDir, "rapp-unlock")

    private fun fileFor(device: String): File {
        val hex = MessageDigest.getInstance("SHA-256").digest(device.toByteArray(Charsets.UTF_8))
            .joinToString("") { "%02x".format(it) }
        return File(dir(), "$hex.bin")
    }

    private fun key(create: Boolean): SecretKey? {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        if (!create) return null
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setUserAuthenticationRequired(false)
                .build()
        )
        return gen.generateKey()
    }

    private fun read(device: String): Map<String, Any>? {
        val f = fileFor(device)
        if (!f.exists()) return null
        val data = f.readBytes()
        if (data.size <= IV_LEN) throw IllegalStateException("short record")
        val k = key(false) ?: throw IllegalStateException("key missing")
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.DECRYPT_MODE, k, GCMParameterSpec(128, data, 0, IV_LEN))
        val json = JSONObject(String(c.doFinal(data, IV_LEN, data.size - IV_LEN), Charsets.UTF_8))
        return mapOf("password" to json.getString("password"), "auto" to json.getBoolean("auto"))
    }

    private fun save(device: String, password: String, auto: Boolean) {
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.ENCRYPT_MODE, key(true))
        val plain = JSONObject().put("password", password).put("auto", auto).toString().toByteArray(Charsets.UTF_8)
        val sealed = c.iv + c.doFinal(plain)
        val d = dir()
        if (!d.isDirectory && !d.mkdirs()) throw IllegalStateException("mkdir")
        val f = fileFor(device)
        val tmp = File(d, f.name + ".tmp")
        tmp.writeBytes(sealed)
        if (!tmp.renameTo(f)) {
            tmp.delete()
            throw IllegalStateException("rename")
        }
    }

    private fun forget(device: String) {
        val f = fileFor(device)
        if (f.exists() && !f.delete()) throw IllegalStateException("delete")
    }

    /** Every remembered password (a wipe, a public device). */
    private fun forgetAll() {
        for (f in dir().listFiles() ?: emptyArray()) {
            if (!f.delete() && f.exists()) throw IllegalStateException("delete")
        }
    }

    companion object {
        const val ALIAS = "rapp-unlock"
        private const val IV_LEN = 12
    }
}
