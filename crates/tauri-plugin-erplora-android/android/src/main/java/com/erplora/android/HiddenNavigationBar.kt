package com.erplora.android

import android.view.Window
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

/**
 * Hides Android's navigation bar while the app is open, as till apps do; a swipe from the edge
 * brings it back for a few seconds. The status bar stays, and so does the strip [SystemBarInsets]
 * reserves for it.
 *
 * Android shows the bar again whenever another window takes the focus (a dialog, another app, the
 * lock screen), so the activity hides it again each time its window gets the focus back.
 */
object HiddenNavigationBar {

    fun hide(window: Window) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        hide(controller::setSystemBarsBehavior, controller::hide)
    }

    fun hide(setBehavior: (Int) -> Unit, hideBars: (Int) -> Unit) {
        setBehavior(WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE)
        hideBars(WindowInsetsCompat.Type.navigationBars())
    }
}
