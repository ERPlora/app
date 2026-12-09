package com.erplora.android

import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * What the window asks Android to hide while the app is open.
 *
 * On a tablet with the three navigation buttons, Android's bottom bar (the app shortcuts plus back,
 * home and recents) stays on screen over the till: 98 of the 1400 px of a Teclast T70, a strip the
 * business needs to sell. Every till app hides it and lets a swipe from the edge bring it back for a
 * moment; the status bar at the top, with the clock, the battery and the Wi-Fi, stays.
 */
class HiddenNavigationBarTest {

    @Test
    fun `hides the navigation bar and only it`() {
        var hidden: Int? = null

        HiddenNavigationBar.hide(setBehavior = {}, hideBars = { hidden = it })

        assertEquals(
            WindowInsetsCompat.Type.navigationBars(),
            hidden,
            "the status bar must stay: the clock, the battery and the Wi-Fi are still needed",
        )
    }

    @Test
    fun `lets a swipe from the edge bring the bar back for a moment`() {
        var behavior: Int? = null

        HiddenNavigationBar.hide(setBehavior = { behavior = it }, hideBars = {})

        assertEquals(
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE,
            behavior,
            "a bar revealed by a swipe must hide itself again, or it stays over the till for good",
        )
    }
}
