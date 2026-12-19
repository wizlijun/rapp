package com.rapphub.rapp

import android.content.Context
import android.content.res.Configuration
import android.os.LocaleList
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import java.util.Locale

/**
 * The language native words are in (i18n spec §2.2): the one the app picked, which Dart tells on `rapp/language`
 * `setLanguage` ('en' | 'zh' | 'ja'); until then, or after a value it does not know, the system's first preferred
 * language: zh… → zh, ja… → ja, anything else → en (as Dart's languageOfSystem). The words are in
 * res/values{,-zh,-ja}/strings.xml and are read through a context made for that language ([string]).
 */
object AppLanguage {
    @Volatile
    private var chosen: String? = null

    /** The last language's context, made again when the language changes. */
    @Volatile
    private var made: Pair<String, Context>? = null

    /** Binds `rapp/language` on the process's engine. */
    fun register(messenger: BinaryMessenger) {
        MethodChannel(messenger, "rapp/language").setMethodCallHandler { call, result ->
            if (call.method != "setLanguage") return@setMethodCallHandler result.notImplemented()
            chosen = known(call.arguments as? String)
            result.success(null)
        }
    }

    /** 'en' | 'zh' | 'ja' as Dart sends it; null for anything else (then the system's language counts). */
    internal fun known(code: String?): String? = when (code) {
        "en", "zh", "ja" -> code
        else -> null
    }

    /** The language for the system's first preferred language [tag] (a BCP 47 tag, null when there is none). */
    internal fun ofSystem(tag: String?): String {
        val t = tag?.lowercase(Locale.ROOT) ?: return "en"
        return when {
            t.startsWith("zh") -> "zh"
            t.startsWith("ja") -> "ja"
            else -> "en"
        }
    }

    /** 'en' | 'zh' | 'ja': the app's pick, else the system's (the app's own configuration, so a per-app language set in the system's settings counts). */
    fun current(context: Context): String {
        chosen?.let { return it }
        val app = context.applicationContext ?: context
        return ofSystem(app.resources.configuration.locales.get(0)?.toLanguageTag())
    }

    /** A context whose resources are in [current]'s language. */
    fun context(context: Context): Context {
        val app = context.applicationContext ?: context
        val lang = current(app)
        made?.let { if (it.first == lang) return it.second }
        val c = Configuration(app.resources.configuration)
        c.setLocales(LocaleList(Locale.forLanguageTag(lang)))
        val ctx = app.createConfigurationContext(c)
        made = lang to ctx
        return ctx
    }

    /** The string [id] in [current]'s language. */
    fun string(context: Context, id: Int): String = context(context).getString(id)
}
