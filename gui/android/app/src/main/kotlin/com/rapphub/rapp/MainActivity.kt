package com.rapphub.rapp

import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.view.View
import com.rapphub.rapp_rime.PreImeFrame
import com.rapphub.rapp_rime.RappRimePlugin
import io.flutter.embedding.android.FlutterFragmentActivity

/**
 * Shows the process's one engine ([RappApplication]); destroying this Activity leaves the engine, its
 * isolate and the hub running, and the next Activity attaches to them. The `rapp/android` channel is
 * [AndroidHost]'s, which this Activity only lends its window to.
 */
class MainActivity : FlutterFragmentActivity() {
    private val host get() = (application as RappApplication).host
    private val speech get() = (application as RappApplication).speech
    private val pos get() = (application as RappApplication).pos

    // The cached-engine path (not provideFlutterEngine): with it Flutter also carries the framework's back
    // handling across a rebuilt Activity.
    override fun getCachedEngineId(): String = RappApplication.ENGINE

    override fun shouldDestroyEngineWithHost(): Boolean = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        host.attach(this)
        speech.attach(this)
        pos.attach(this)
        host.alerts.tapped(intent)
    }

    // A tapped 后台提醒 notification while this Activity is up (singleTop).
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        host.alerts.tapped(intent)
    }

    // The Flutter view goes inside a frame that sees hardware keys before the system input method: with a hardware
    // keyboard the built-in Rime takes them, and 豆包 or 微信输入法 never get a say (rapp_rime).
    override fun setContentView(view: View) {
        super.setContentView(PreImeFrame(this, view))
    }

    // The manifest lists keyboard|keyboardHidden in configChanges, so a keyboard coming or going lands here.
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        host.configChanged(newConfig)
        RappRimePlugin.shared?.configChanged(newConfig)
    }

    override fun onPause() {
        speech.interrupt()
        RappRimePlugin.shared?.pause()
        super.onPause()
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        host.onActivityResult(requestCode, resultCode, data)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        speech.onRequestPermissionsResult(requestCode, grantResults)
        pos.onRequestPermissionsResult(requestCode, grantResults)
        host.alerts.onPermission(requestCode, grantResults)
        Files.onCameraPermission(this, requestCode, grantResults)
    }

    override fun onDestroy() {
        host.detach(this)
        speech.detach(this)
        pos.detach(this)
        super.onDestroy()
    }
}
