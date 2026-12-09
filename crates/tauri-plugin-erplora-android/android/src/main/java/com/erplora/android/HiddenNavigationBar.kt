package com.erplora.android

import android.view.Window
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

/**
 * Hides Android's navigation bar of buttons while the app is open, as till apps do; a swipe from
 * the edge brings it back for a few seconds. The status bar stays, and so does the strip
 * [SystemBarInsets] reserves for it.
 *
 * Only a bar of buttons: with gesture navigation the bar is a thin line that takes no taps, and
 * hiding it would make Back and Home take two swipes. The part of the screen that takes taps is
 * read ignoring whether the bar is shown right now, because once hidden it would report nothing,
 * and only at the bottom and the sides, where the navigation bar sits: the status bar at the top
 * takes taps too.
 *
 * Android shows the bar again whenever another window takes the focus (a dialog, another app, the
 * lock screen), so the activity hides it again each time its window gets the focus back.
 */
object HiddenNavigationBar {

    fun hide(window: Window) {
        val insets = ViewCompat.getRootWindowInsets(window.decorView) ?: return
        val tappable = insets.getInsetsIgnoringVisibility(WindowInsetsCompat.Type.tappableElement())
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        hide(tappable, controller::setSystemBarsBehavior, controller::hide)
    }

    fun hide(tappable: Insets, setBehavior: (Int) -> Unit, hideBars: (Int) -> Unit) {
        if (tappable.bottom == 0 && tappable.left == 0 && tappable.right == 0) return
        setBehavior(WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE)
        hideBars(WindowInsetsCompat.Type.navigationBars())
    }
}
