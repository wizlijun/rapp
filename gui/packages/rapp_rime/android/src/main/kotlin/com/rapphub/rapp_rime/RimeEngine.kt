package com.rapphub.rapp_rime

import android.content.Context
import android.os.Handler
import android.os.Looper
import org.json.JSONObject
import java.io.File
import java.util.concurrent.Executors

/// librime in the app, the Android twin of iOS's `RimeEngine.swift`. Main thread only, except the load, which
/// runs on a background thread while [loading] is true; nothing else may touch the engine until it finishes.
internal class RimeEngine(private val context: Context) {
  enum class Dictionary(val wire: String) {
    BUNDLED("bundled"), USER("user");

    companion object {
      fun of(s: String?) = entries.firstOrNull { it.wire == s } ?: BUNDLED
    }
  }

  sealed class State {
    object Off : State()
    object Starting : State()
    object Ready : State()
    data class Error(val message: String) : State()
  }

  var state: State = State.Off
    private set(value) {
      if (value != field) {
        field = value
        onState?.invoke(value)
      }
    }

  /// The dictionary of the current load attempt (ready, failed or still loading); null once released.
  var loaded: Dictionary? = null
    private set
  var loading = false
    private set
  val ready: Boolean get() = state == State.Ready
  var onState: ((State) -> Unit)? = null

  private var session = 0L
  private var initialized = false
  private var generation = 0
  private val main = Handler(Looper.getMainLooper())
  private val worker = Executors.newSingleThreadExecutor { r -> Thread(r, "rapp-rime-load") }

  // --- folders ---

  private val root: File get() = File(context.filesDir, "rime")
  private val bundledShared: File get() = File(root, "shared")
  private val bundledUser: File get() = File(root, "user")

  /// 「我的目录」: Android/data/<app>/files/Rime, reachable from a computer over USB or a file manager. Both the
  /// shared and the user dir, so no bundled `default.custom.yaml` can patch the user's `schema_list`.
  val userFolder: File get() = File(context.getExternalFilesDir(null) ?: context.filesDir, "Rime")
  val userFolderReady: Boolean get() = File(userFolder, "default.yaml").isFile

  private fun dirs(d: Dictionary): Pair<File, File> = when (d) {
    Dictionary.BUNDLED -> bundledShared to bundledUser
    Dictionary.USER -> userFolder to userFolder
  }

  /// Removes the compiled tables, so the next load deploys from scratch. Not while loading.
  fun removeBuild(d: Dictionary) {
    File(dirs(d).second, "build").deleteRecursively()
  }

  private fun assetVersion(): String =
    runCatching { context.assets.open("$ASSETS/$VERSION_FILE").bufferedReader().use { it.readText().trim() } }
      .getOrDefault("").ifEmpty { "unknown" }

  /// Copies the bundled RimeData out of the APK when its version changed (librime needs real files). Background.
  private fun extractBundled(version: String) {
    val stamp = File(bundledShared, VERSION_FILE)
    if (stamp.isFile && stamp.readText().trim() == version) return
    bundledShared.deleteRecursively()
    bundledShared.mkdirs()
    val names = context.assets.open("$ASSETS/files.txt").bufferedReader().use { r ->
      r.readLines().map { it.trim() }.filter { it.isNotEmpty() }
    }
    for (name in names) {
      if (name == VERSION_FILE) continue
      val out = File(bundledShared, name)
      out.parentFile?.mkdirs()
      context.assets.open("$ASSETS/$name").use { input -> out.outputStream().use { input.copyTo(it) } }
    }
    // Last, so a copy cut short is redone next time.
    stamp.writeText(version)
  }

  // --- lifecycle ---

  /// Loads [d] (releasing whatever is loaded first): copy, initialize, deploy on a background thread, then
  /// `create_session` back on main. [done] runs on main when it settles.
  fun start(d: Dictionary, done: () -> Unit) {
    check(!loading) { "RimeEngine.start while loading" }
    teardown()
    loaded = d
    if (d == Dictionary.USER && !userFolderReady) {
      state = State.Error("我的目录（Android/data/…/files/Rime）里没有 default.yaml")
      done()
      return
    }
    val (shared, user) = dirs(d)
    generation += 1
    val gen = generation
    loading = true
    state = State.Starting
    worker.execute {
      var started = false
      val error = runCatching {
        val dist = if (d == Dictionary.BUNDLED) assetVersion().also { extractBundled(it) } else "user"
        val logs = File(user, "logs").apply { mkdirs() }
        shared.mkdirs()
        RimeNative.start(shared.path, user.path, logs.path, dist)
        started = true
        RimeNative.join()
        if (RimeNative.deployFailed()) "部署失败" else null
      }.getOrElse { "载入失败：${it.message ?: it.javaClass.simpleName}" }
      main.post {
        if (gen != generation) return@post
        initialized = started
        loading = false
        state = if (error != null) {
          State.Error(error)
        } else {
          session = RimeNative.createSession()
          if (session != 0L) State.Ready else State.Error("建立会话失败")
        }
        done()
      }
    }
  }

  /// Destroys the session, then finalizes; pushes `off`. Not while loading.
  fun stop() {
    check(!loading) { "RimeEngine.stop while loading" }
    teardown()
    loaded = null
    state = State.Off
  }

  /// The plugin is going away: drop any load in flight (its result is ignored), end the session when none is, and
  /// let the load thread end. A load still running finishes on its own; librime then stays up until the process ends.
  fun close() {
    generation += 1
    onState = null
    if (!loading) teardown()
    worker.shutdown()
  }

  private fun teardown() {
    if (initialized) {
      RimeNative.stop(session)
      session = 0
      initialized = false
    }
  }

  // --- session ---

  /// One key into the engine; true when it took the key.
  fun process(keysym: Int, mask: Int): Boolean = ready && RimeNative.processKey(session, keysym, mask)

  /// The raw input being composed ("nihao"), empty when not composing.
  val input: String get() = if (ready) RimeNative.input(session).toString(Charsets.UTF_8) else ""

  val ascii: Boolean get() = ready && RimeNative.getAscii(session)

  fun setAscii(on: Boolean) {
    if (ready) RimeNative.setAscii(session, on)
  }

  fun clear() {
    if (ready) RimeNative.clear(session)
  }

  fun select(index: Int) {
    if (ready) RimeNative.select(session, index)
  }

  fun page(next: Boolean) {
    if (ready) RimeNative.page(session, next)
  }

  /// The `update` payload: what to commit (the engine's pending commit, then [extra]), the composition and the
  /// menu. Same shape as iOS.
  fun update(extra: String = ""): HashMap<String, Any> {
    if (!ready) {
      return hashMapOf(
        "commit" to extra, "preedit" to "", "caret" to 0, "input" to "", "ascii" to false,
        "menu" to hashMapOf("rows" to ArrayList<Any>(), "cursor" to -1, "previous" to false, "next" to false),
      )
    }
    val j = JSONObject(RimeNative.update(session).toString(Charsets.UTF_8))
    val m = j.getJSONObject("menu")
    val rowsJson = m.getJSONArray("rows")
    val rows = ArrayList<Any>()
    for (i in 0 until rowsJson.length()) {
      val r = rowsJson.getJSONObject(i)
      rows.add(hashMapOf("index" to r.getInt("index"), "label" to r.getString("label"), "text" to r.getString("text")))
    }
    return hashMapOf(
      "commit" to j.getString("commit") + extra,
      "preedit" to j.getString("preedit"),
      "caret" to j.getInt("caret"),
      "input" to j.getString("input"),
      "ascii" to j.getBoolean("ascii"),
      "menu" to hashMapOf(
        "rows" to rows, "cursor" to m.getInt("cursor"),
        "previous" to m.getBoolean("previous"), "next" to m.getBoolean("next"),
      ),
    )
  }

  companion object {
    private const val ASSETS = "RimeData"
    private const val VERSION_FILE = "rapp_rime_data_version"
  }
}
