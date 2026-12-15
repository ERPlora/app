package com.erplora.android

import android.content.Context
import android.content.pm.PackageManager
import android.os.SystemClock
import android.webkit.GeolocationPermissions
import androidx.core.content.ContextCompat

/**
 * How the app answers a page of ours that asks where the device is.
 *
 * wry pauses the WebView whenever the activity pauses (`WryActivity.onPause`), and a paused WebView
 * drops the page's pending position request. Android's location dialog pauses the activity, so the
 * person's answer reaches a request that no longer exists, and the page asks again as the activity
 * resumes. Handing that second ask to wry would ask Android again: a «no» would never reach the page,
 * and once Android stops showing its dialog every ask would come straight back, the system's
 * permission screen opening and closing in a loop until the app is torn down.
 *
 * So Android is asked only while its answer is unknown. With the position given, precise or
 * approximate, the page gets it at once: wry asks again on every request until the precise one is
 * given, and the person who chose the approximate one would see the dialog in the same loop. A «no»
 * the person has just given answers the page's next ask itself, as `PERMISSION_DENIED`.
 */
class LocationPrompt(
    private val granted: () -> Boolean,
    private val now: () -> Long,
) {
    private var refusedAt: Long? = null

    /** Answers [callback] when Android's answer is already known, or asks Android through [askAndroid]. */
    fun answer(
        origin: String?,
        callback: GeolocationPermissions.Callback,
        askAndroid: (GeolocationPermissions.Callback) -> Unit,
    ) {
        when {
            granted() -> callback.invoke(origin, true, false)
            justRefused() -> callback.invoke(origin, false, false)
            else -> askAndroid(remembering(callback))
        }
    }

    /** [callback], keeping Android's «no» for the ask that comes back with the resumed WebView. */
    private fun remembering(callback: GeolocationPermissions.Callback) =
        GeolocationPermissions.Callback { asked, allow, retain ->
            refusedAt = if (allow) null else now()
            callback.invoke(asked, allow, retain)
        }

    private fun justRefused(): Boolean {
        val at = refusedAt ?: return false
        return now() - at in 0 until REFUSAL_HOLD_MS
    }

    companion object {
        /** How long a «no» keeps answering: the page's ask comes back as soon as the activity resumes. */
        const val REFUSAL_HOLD_MS = 5_000L

        /** Whether Android has given the app the position, precise or approximate, as [check] reports it. */
        fun anyGranted(check: (String) -> Int): Boolean =
            listOf(PermissionPolicy.ACCESS_COARSE_LOCATION, PermissionPolicy.ACCESS_FINE_LOCATION)
                .any { check(it) == PackageManager.PERMISSION_GRANTED }

        /** The prompt of the app's window, reading the permissions [context] holds. */
        fun of(context: Context) = LocationPrompt(
            granted = { anyGranted { ContextCompat.checkSelfPermission(context, it) } },
            now = SystemClock::elapsedRealtime,
        )
    }
}
