package com.erplora.android

import androidx.core.graphics.Insets
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/**
 * What the window asks Android to hide while the app is open.
 *
 * On a tablet with the three navigation buttons, Android's bottom bar (the app shortcuts plus back,
 * home and recents) stays on screen over the till: 98 of the 1400 px of a Teclast T70, a strip the
 * business needs to sell. Every till app hides it and lets a swipe from the edge bring it back for a
 * moment; the status bar at the top, with the clock, the battery and the Wi-Fi, stays.
 *
 * With gesture navigation there is no bar of buttons, only the thin gesture line, and hiding it
 * would make Back and Home take two swipes instead of one, so the window leaves it as Android
 * draws it. Android tells the two apart by the part of the bar that takes taps: none with gestures.
 */
class HiddenNavigationBarTest {

    private val buttonsAtTheBottom = Insets.of(0, 0, 0, 98)

    @Test
    fun `hides a navigation bar of buttons and only it`() {
        var hidden: Int? = null

        HiddenNavigationBar.hide(buttonsAtTheBottom, setBehavior = {}, hideBars = { hidden = it })

        assertEquals(
            WindowInsetsCompat.Type.navigationBars(),
            hidden,
            "the status bar must stay: the clock, the battery and the Wi-Fi are still needed",
        )
    }

    @Test
    fun `lets a swipe from the edge bring the bar back for a moment`() {
        var behavior: Int? = null

        HiddenNavigationBar.hide(buttonsAtTheBottom, setBehavior = { behavior = it }, hideBars = {})

        assertEquals(
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE,
            behavior,
            "a bar revealed by a swipe must hide itself again, or it stays over the till for good",
        )
    }

    @Test
    fun `hides the buttons of a phone held sideways too`() {
        var hidden: Int? = null

        HiddenNavigationBar.hide(Insets.of(0, 0, 126, 0), setBehavior = {}, hideBars = { hidden = it })

        assertEquals(WindowInsetsCompat.Type.navigationBars(), hidden)
    }

    @Test
    fun `leaves gesture navigation as Android draws it`() {
        var behavior: Int? = null
        var hidden: Int? = null

        HiddenNavigationBar.hide(Insets.NONE, setBehavior = { behavior = it }, hideBars = { hidden = it })

        assertNull(hidden, "hiding the gesture line makes Back and Home take two swipes")
        assertNull(behavior)
    }

    /**
     * The status bar takes taps too, so with gesture navigation the window still reports a tappable
     * strip at the top. Seen on an Android 15 tablet emulator: the gesture line was hidden because
     * of it.
     */
    @Test
    fun `does not take the status bar for a bar of buttons`() {
        var hidden: Int? = null

        HiddenNavigationBar.hide(Insets.of(0, 48, 0, 0), setBehavior = {}, hideBars = { hidden = it })

        assertNull(hidden, "with gesture navigation only the status bar takes taps")
    }
}
