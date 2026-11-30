package com.rapphub.rapp_rime

import android.content.Context
import android.view.KeyEvent
import android.view.View
import android.widget.FrameLayout

/// Wraps the Flutter view so hardware keys reach the built-in input method before the system one
/// ([RappRimePlugin.preIme]). The Activity puts it around the view it is given in `setContentView`.
class PreImeFrame(context: Context, private val content: View) : FrameLayout(context) {
  private val seen = PreImeSeen()

  init {
    addView(content, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
  }

  override fun dispatchKeyEventPreIme(event: KeyEvent): Boolean {
    seen.saw(event.eventTime, event.keyCode, event.action, event.repeatCount)
    return RappRimePlugin.shared?.preIme(event, content) == true || super.dispatchKeyEventPreIme(event)
  }

  // A hardware key the pre-IME pass never saw (nothing had focus when it came, so the system input method had no
  // view to serve either): the built-in one gets it here, or the first letter typed after the app starts goes in as
  // text. Keys a soft keyboard sends never take the pre-IME pass and are left alone.
  override fun dispatchKeyEvent(event: KeyEvent): Boolean {
    val time = event.eventTime
    if (seen.take(time, event.keyCode, event.action, event.repeatCount)) return super.dispatchKeyEvent(event)
    if (event.flags and KeyEvent.FLAG_SOFT_KEYBOARD != 0) return super.dispatchKeyEvent(event)
    // Marked first: Flutter sends a key it leaves back down from the root, and that copy must pass straight through.
    seen.saw(time, event.keyCode, event.action, event.repeatCount)
    return RappRimePlugin.shared?.preIme(event, content) == true || super.dispatchKeyEvent(event)
  }
}
