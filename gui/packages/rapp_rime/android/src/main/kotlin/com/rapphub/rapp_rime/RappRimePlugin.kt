package com.rapphub.rapp_rime

import android.content.Context
import android.content.res.Configuration
import android.util.Log
import android.view.KeyEvent
import android.view.View
import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/// The built-in Rime input method for hardware keyboards on Android, on the `rapp/rime` channel (the twin of
/// iOS's `RappRimePlugin.swift`). Dart says when it is wanted (`configure`, `active`); while it is active every
/// hardware key comes here before the system input method ([preIme]), so 豆包, 微信输入法 and the rest never see
/// them. Main thread only. Lives with the Flutter engine, which outlives the Activity.
class RappRimePlugin : FlutterPlugin, MethodChannel.MethodCallHandler {
  private var channel: MethodChannel? = null
  private var context: Context? = null
  private var engine: RimeEngine? = null

  // What Dart wants.
  private var enabled = false
  private var dictionary = RimeEngine.Dictionary.BUNDLED

  /// The editor has focus, the switch is on and set to 「内」.
  private var active = false

  /// The engine should be loaded (`LoadPolicy` on iOS): latched once the switch is on with a hardware keyboard.
  private var wanted = false
  private var redeployPending = false
  private var keyboard = false

  private val route = KeyRoute()
  private var lastAscii: Boolean? = null

  override fun onAttachedToEngine(binding: FlutterPlugin.FlutterPluginBinding) {
    val ctx = binding.applicationContext
    context = ctx
    keyboard = hasKeyboard(ctx.resources.configuration)
    val e = RimeEngine(ctx)
    e.onState = { state ->
      pushStatus()
      // The composition went away with the session (released, reloaded, failed): Dart drops its copy.
      if (state != RimeEngine.State.Starting) push()
    }
    engine = e
    channel = MethodChannel(binding.binaryMessenger, "rapp/rime").also { it.setMethodCallHandler(this) }
    shared = this
    Log.i(TAG, "librime ${version()}")
  }

  override fun onDetachedFromEngine(binding: FlutterPlugin.FlutterPluginBinding) {
    channel?.setMethodCallHandler(null)
    channel = null
    if (shared === this) shared = null
    engine?.close()
    engine = null
  }

  private fun version(): String = runCatching { RimeNative.version() }.getOrElse { "unavailable (${it.message})" }

  // --- channel ---

  override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
    val e = engine ?: return result.error("gone", "rapp_rime detached", null)
    when (call.method) {
      "version" -> result.success(version())
      "configure" -> {
        enabled = call.argument<Boolean>("enabled") ?: false
        dictionary = RimeEngine.Dictionary.of(call.argument<String>("dictionary"))
        latch()
        reconcile()
        pushStatus()
        result.success(null)
      }
      "active" -> {
        val on = call.argument<Boolean>("on") ?: false
        // Keys already down keep their way ([KeyRoute]): a swallowed press's release stays swallowed.
        active = on
        reconcile()
        // Letters type-to-compose held back: into the engine now, or all back to Dart (never some of each).
        val typed = call.argument<String>("typed") ?: ""
        result.success(replay(typed))
      }
      "select" -> {
        val index = call.argument<Int>("index")
        if (index != null && e.ready) {
          e.select(index)
          push()
        }
        result.success(null)
      }
      "page" -> {
        if (e.ready) {
          e.page(call.argument<Boolean>("next") ?: true)
          push()
        }
        result.success(null)
      }
      "flush" -> {
        // Always answers with an update, even with no engine: Dart holds edits back until it comes.
        flush()
        result.success(null)
      }
      "interrupt" -> {
        if (active && e.ready) interruptChord()
        result.success(null)
      }
      "ascii" -> {
        if (e.ready) {
          e.setAscii(call.argument<Boolean>("on") ?: false)
          push()
        }
        result.success(null)
      }
      "clear" -> {
        e.clear()
        push()
        result.success(null)
      }
      "redeploy" -> {
        redeployPending = true
        reconcile()
        result.success(null)
      }
      "userFolder" -> result.success(hashMapOf("path" to e.userFolder.path, "ready" to e.userFolderReady))
      else -> result.notImplemented()
    }
  }

  private fun latch() {
    wanted = enabled && (wanted || keyboard)
  }

  /// Brings the engine in line with what Dart wants. A load in progress finishes first, then this runs again.
  private fun reconcile() {
    val e = engine ?: return
    if (e.loading) return
    if (!(enabled && wanted)) {
      if (e.loaded != null) e.stop()
      if (redeployPending) {
        redeployPending = false
        e.removeBuild(dictionary)
      }
      return
    }
    if (!redeployPending && e.loaded == dictionary) return
    if (redeployPending) {
      redeployPending = false
      e.stop()
      e.removeBuild(dictionary)
    }
    e.start(dictionary) { reconcile() }
  }

  private fun pushStatus() {
    val (state, message) = when (val s = engine?.state ?: RimeEngine.State.Off) {
      RimeEngine.State.Off -> "off" to ""
      RimeEngine.State.Starting -> "starting" to ""
      RimeEngine.State.Ready -> "ready" to ""
      is RimeEngine.State.Error -> "error" to s.message
    }
    channel?.invokeMethod("status", hashMapOf("state" to state, "message" to message, "keyboard" to keyboard))
  }

  /// [delete]: how many ⌫ Dart applies at the caret after the commit.
  private fun push(extra: String = "", delete: Int = 0) {
    val e = engine ?: return
    val update = e.update(extra)
    if (delete > 0) update["delete"] = delete
    lastAscii = update["ascii"] as? Boolean
    channel?.invokeMethod("update", update)
  }

  /// Commits the raw input as typed and clears the composition.
  private fun flush() {
    val e = engine ?: return
    val raw = e.input
    e.clear()
    push(extra = raw)
  }

  /// The type-to-compose letters, into the engine one by one; what is left for Dart to insert itself.
  private fun replay(typed: String): String {
    val e = engine ?: return typed
    if (typed.isEmpty()) return ""
    if (!(active && e.ready)) return typed
    for (c in typed) {
      val k = RimeKeys.forChar(c)
      // As a live press: taken, or committed through Dart as text.
      if (k != null && e.process(k.keysym, k.mask)) push() else push(extra = c.toString())
    }
    return ""
  }

  // --- events (from the Activity) ---

  /// The Activity's configuration changed: a hardware keyboard may have come or gone.
  fun configChanged(config: Configuration) {
    keyboard = hasKeyboard(config)
    if (!keyboard) {
      route.clear() // a key held while the keyboard went away never comes up
      // The soft keyboard can't reach the engine: what was being composed goes in as typed.
      if (engine?.ready == true && engine?.input?.isNotEmpty() == true) flush()
    }
    latch()
    reconcile()
    pushStatus()
  }

  /// The Activity paused: the letters typed so far are committed as typed.
  fun pause() {
    val e = engine ?: return
    if (e.input.isNotEmpty()) flush()
  }

  // --- keys ---

  /// A hardware key, before the system input method sees it. True when it was handled here (taken by the engine,
  /// committed through Dart, or handed straight to [view]); false lets it take the normal path.
  fun preIme(event: KeyEvent, view: View): Boolean {
    if (event.isSystem) return false // BACK, HOME, volume, media
    val code = event.keyCode
    val e = engine ?: return false
    // Same rule as Dart's "who owns the keys": no QWERTY keyboard, no engine.
    val live = active && keyboard && e.ready
    when (event.action) {
      KeyEvent.ACTION_UP -> {
        // The release follows its press: to the engine when the press went there. Modifiers always reach it too
        // (Shift's release is how Rime toggles 中/英; their presses go to the engine and on to Flutter).
        val way = route.released(code)
        if (live && (way == Way.ENGINE || RimeKeys.isModifier(code))) {
          rimeKey(event)?.let { k ->
            if (e.process(k.keysym, k.mask or RimeKeys.RELEASE) || e.ascii != lastAscii) push()
          }
        }
        return when (way) {
          Way.ENGINE -> true
          Way.FLUTTER -> {
            view.dispatchKeyEvent(event)
            true
          }
          Way.SYSTEM -> false
        }
      }
      KeyEvent.ACTION_DOWN -> {}
      else -> return false // ACTION_MULTIPLE (deprecated): the normal path
    }
    if (event.repeatCount > 0) {
      when (route.held(code)) {
        Way.FLUTTER -> {
          chord(event)
          view.dispatchKeyEvent(event)
          return true
        }
        Way.SYSTEM -> return false
        Way.ENGINE -> {
          if (!live) return true
          val k = rimeKey(event)
          if (k != null && send(k, RimeKeys.typedText(event.metaState, unicode(event)))) return true
          // Declined now (⌫ held past the composition): the rest of the repeats go to Flutter.
          route.pressed(code, Way.FLUTTER)
          view.dispatchKeyEvent(event)
          return true
        }
        null -> {} // a press whose first down never came here: a fresh press
      }
    }
    if (!live) {
      route.pressed(code, Way.SYSTEM)
      return false
    }
    val k = rimeKey(event)
    if (RimeKeys.isModifier(code)) {
      // To the engine, and on to Flutter, whose modifier state must stay right.
      if (k != null && (e.process(k.keysym, k.mask) || e.ascii != lastAscii)) push()
      route.pressed(code, Way.FLUTTER)
      view.dispatchKeyEvent(event)
      return true
    }
    if (k == null) {
      // Unmapped (F-keys, accented letters): straight to Flutter, past the system IME.
      chord(event)
      route.pressed(code, Way.FLUTTER)
      view.dispatchKeyEvent(event)
      return true
    }
    if (send(k, RimeKeys.typedText(event.metaState, unicode(event)))) {
      route.pressed(code, Way.ENGINE)
      return true
    }
    // Declined, no text (arrows, Enter, Tab, ⌫ with nothing composed, Ctrl shortcuts): Flutter, past the IME.
    route.pressed(code, Way.FLUTTER)
    view.dispatchKeyEvent(event)
    return true
  }

  /// One key into the engine. Printable text the engine leaves is committed through Dart. True when taken.
  private fun send(k: RimeKey, text: String?): Boolean {
    val e = engine ?: return false
    if (e.process(k.keysym, k.mask)) {
      push()
      return true
    }
    if (text == null) return false
    push(extra = text)
    return true
  }

  /// A press the engine never sees while Shift or Control is held: told something came between, or the
  /// modifier's release would toggle 中/英 (`ChordPolicy`).
  private fun chord(event: KeyEvent) {
    if (RimeKeys.isModifier(event.keyCode)) return
    if (event.metaState and (KeyEvent.META_SHIFT_ON or KeyEvent.META_CTRL_ON) == 0) return
    val e = engine ?: return
    if (active && e.ready) interruptChord()
  }

  private fun interruptChord() {
    val e = engine ?: return
    val down = e.process(RimeKeys.VOID_SYMBOL, 0)
    val up = e.process(RimeKeys.VOID_SYMBOL, RimeKeys.RELEASE)
    if (down || up || e.ascii != lastAscii) push()
  }

  private fun unicode(event: KeyEvent): Int = event.getUnicodeChar(event.metaState)

  private fun rimeKey(event: KeyEvent): RimeKey? = RimeKeys.map(
    event.keyCode, event.metaState, unicode(event),
    event.getUnicodeChar(event.metaState and (KeyEvent.META_SHIFT_ON or KeyEvent.META_CAPS_LOCK_ON)),
  )

  companion object {
    private const val TAG = "rapp_rime"

    /// The live plugin, for the Activity's key routing and lifecycle calls.
    @JvmStatic
    var shared: RappRimePlugin? = null
      private set

    /// A full hardware keyboard is attached and not hidden.
    @JvmStatic
    fun hasKeyboard(c: Configuration): Boolean =
      c.keyboard == Configuration.KEYBOARD_QWERTY && c.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO
  }
}
