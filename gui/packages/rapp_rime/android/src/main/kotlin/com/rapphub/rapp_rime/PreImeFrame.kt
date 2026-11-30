package com.rapphub.rapp_rime

import android.content.Context
import android.view.KeyEvent
import android.view.View
import android.widget.FrameLayout

/// Wraps the Flutter view so hardware keys reach the built-in input method before the system one
/// ([RappRimePlugin.preIme]). The Activity puts it around the view it is given in `setContentView`.
class PreImeFrame(context: Context, private val content: View) : FrameLayout(context) {
  init {
    addView(content, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
  }

  override fun dispatchKeyEventPreIme(event: KeyEvent): Boolean =
    RappRimePlugin.shared?.preIme(event, content) == true || super.dispatchKeyEventPreIme(event)
}
