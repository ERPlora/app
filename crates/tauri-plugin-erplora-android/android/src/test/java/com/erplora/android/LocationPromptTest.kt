package com.erplora.android

import android.content.pm.PackageManager
import android.webkit.GeolocationPermissions
import android.webkit.WebChromeClient
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * A page of ours asking where the device is, as Chromium and wry really behave in the app.
 *
 * wry pauses the WebView whenever the activity pauses, and Android's location dialog pauses the
 * activity: the request wry asks Android for is gone by the time the person answers, and the page
 * asks again as the activity resumes. These tests replay that sequence.
 */
class LocationPromptTest {

    private val hub = "https://panaderia.a.erplora.com/"

    @Test
    fun `a no reaches the page when it asks again after the dialog, and Android is asked once`() {
        val wry = AndroidThroughWry()
        val client = gate(wry)

        client.onGeolocationPermissionsShowPrompt(hub, PageRequest())
        wry.androidAnswers(allow = false)
        val again = PageRequest()
        client.onGeolocationPermissionsShowPrompt(hub, again)

        assertEquals(Triple(hub, false, false), again.answer, "the page must get PERMISSION_DENIED")
        assertEquals(1, wry.asks, "asking Android again opens and closes its screen in a loop")
    }

    @Test
    fun `a later tap asks Android again, which decides whether its dialog shows`() {
        val clock = Clock()
        val wry = AndroidThroughWry()
        val client = gate(wry, clock)

        client.onGeolocationPermissionsShowPrompt(hub, PageRequest())
        wry.androidAnswers(allow = false)
        client.onGeolocationPermissionsShowPrompt(hub, PageRequest())
        clock.ms += LocationPrompt.REFUSAL_HOLD_MS
        val later = PageRequest()
        client.onGeolocationPermissionsShowPrompt(hub, later)

        assertEquals(2, wry.asks, "a no must not outlive the ask that came back with it")
        assertNull(later.answer, "wry answers it, after asking Android")
    }

    @Test
    fun `with the position already given the page gets it and Android is not asked`() {
        val wry = AndroidThroughWry()
        val page = PageRequest()
        gate(wry, granted = Granted(true)).onGeolocationPermissionsShowPrompt(hub, page)

        assertEquals(Triple(hub, true, false), page.answer)
        assertEquals(0, wry.asks, "wry asks again whenever the precise position is missing")
    }

    @Test
    fun `an approximate position chosen in the dialog reaches the page, and Android is asked once`() {
        val granted = Granted(false)
        val wry = AndroidThroughWry()
        val client = gate(wry, granted = granted)

        client.onGeolocationPermissionsShowPrompt(hub, PageRequest())
        granted.now = true
        wry.androidAnswers(allow = true)
        val again = PageRequest()
        client.onGeolocationPermissionsShowPrompt(hub, again)

        assertEquals(Triple(hub, true, false), again.answer)
        assertEquals(1, wry.asks, "asking Android again opens its dialog every time")
    }

    @Test
    fun `a position given in the settings right after a no reaches the page`() {
        val granted = Granted(false)
        val wry = AndroidThroughWry()
        val client = gate(wry, granted = granted)

        client.onGeolocationPermissionsShowPrompt(hub, PageRequest())
        wry.androidAnswers(allow = false)
        granted.now = true
        val again = PageRequest()
        client.onGeolocationPermissionsShowPrompt(hub, again)

        assertEquals(Triple(hub, true, false), again.answer, "what Android says now wins over the last no")
    }

    @Test
    fun `either location permission gives the position`() {
        fun only(vararg given: String): (String) -> Int =
            { if (it in given) PackageManager.PERMISSION_GRANTED else PackageManager.PERMISSION_DENIED }

        assertTrue(LocationPrompt.anyGranted(only(PermissionPolicy.ACCESS_COARSE_LOCATION)), "approximate")
        assertTrue(LocationPrompt.anyGranted(only(PermissionPolicy.ACCESS_FINE_LOCATION)), "precise")
        assertFalse(LocationPrompt.anyGranted(only()), "neither")
    }

    // ── Fakes ───────────────────────────────────────────────────────────────────────────────────

    private fun gate(wry: WebChromeClient, clock: Clock = Clock(), granted: Granted = Granted(false)) =
        OriginGuardedChromeClient(wry, LocationPrompt(granted = { granted.now }, now = { clock.ms }))

    /** Whether Android has given the app the position, precise or approximate. */
    private class Granted(var now: Boolean)

    private class Clock {
        var ms = 1_000_000L
    }

    /** The page's pending `getCurrentPosition`: what Chromium hands the app to answer. */
    private class PageRequest : GeolocationPermissions.Callback {
        var answer: Triple<String?, Boolean, Boolean>? = null
        override fun invoke(origin: String?, allow: Boolean, retain: Boolean) {
            answer = Triple(origin, allow, retain)
        }
    }

    /**
     * Stands in for wry's `RustWebChromeClient`: every prompt it gets launches Android's location
     * dialog, and the person's answer comes back later through the callback it was handed.
     */
    private class AndroidThroughWry : WebChromeClient() {
        var asks = 0
        private var pending: Pair<String?, GeolocationPermissions.Callback?>? = null

        override fun onGeolocationPermissionsShowPrompt(origin: String?, callback: GeolocationPermissions.Callback?) {
            asks++
            pending = origin to callback
        }

        fun androidAnswers(allow: Boolean) {
            val (origin, callback) = checkNotNull(pending) { "Android was not asked" }
            pending = null
            callback?.invoke(origin, allow, false)
        }
    }
}
