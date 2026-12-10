package com.erplora.android

import android.content.Context
import android.os.SystemClock
import android.util.Log
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.Lifecycle

/**
 * Restarts the app, once, when its window has not painted anything long after it opened.
 *
 * Seen on MediaTek tablets (Android 15 and 16): on the first launch after the app is force-stopped,
 * the system refuses to start the WebView's renderer (`ActivityManager: Unable to launch app … for
 * service …SandboxedProcessService…: process is bad`) and the WebView never asks again, so the
 * window stays white, with the network fine, until somebody kills the app. The same screen opened
 * again in a new process paints normally ([AppRestart]).
 *
 * "Painted" is the page's content height: it comes from the renderer's frames, so it stays at zero
 * only while no page — not even the WebView's own error page or the offline screen — has ever been
 * drawn.
 */
object BlankWindowRescue {
    /** How long a window may stay without a painted page. A slow first load is well under it. */
    const val PAINT_DEADLINE_MS = 30_000L

    /** If a restart did not help, a loop of them would not either; the next one waits this long. */
    const val RESTART_SPACING_MS = 10 * 60_000L

    private const val TAG = "erplora"
    private const val PREFERENCES = "erplora.blank_window"
    private const val LAST_RESTART = "last_restart"

    enum class Presence { FRONT, BEHIND, GONE }

    enum class Verdict { DONE, LOOK_AGAIN, RESTART, LEAVE_IT }

    interface Window {
        fun paintedHeight(): Int

        fun presence(): Presence
    }

    /** Where the last automatic restart is kept (the clock of [decide]), and the restart itself. */
    interface Restarts {
        fun last(): Long?

        fun restart(at: Long)
    }

    /** `now` and `lastRestart` count from the device's last boot. */
    fun decide(paintedHeight: Int, presence: Presence, now: Long, lastRestart: Long?): Verdict {
        val recentlyRestarted = lastRestart != null && now >= lastRestart && now - lastRestart < RESTART_SPACING_MS
        return when {
            paintedHeight > 0 || presence == Presence.GONE -> Verdict.DONE
            presence == Presence.BEHIND -> Verdict.LOOK_AGAIN
            recentlyRestarted -> Verdict.LEAVE_IT
            else -> Verdict.RESTART
        }
    }

    fun start(
        window: Window,
        restarts: Restarts,
        clock: () -> Long,
        later: (Long, () -> Unit) -> Unit,
        log: (String) -> Unit,
    ) {
        fun look() {
            when (decide(window.paintedHeight(), window.presence(), clock(), restarts.last())) {
                Verdict.DONE -> Unit
                Verdict.LOOK_AGAIN -> later(PAINT_DEADLINE_MS, ::look)
                Verdict.LEAVE_IT -> log("the window has painted nothing, but the app was restarted for that a moment ago")
                Verdict.RESTART -> {
                    log("the window has painted nothing in ${PAINT_DEADLINE_MS / 1000} s: restarting the app")
                    restarts.restart(clock())
                }
            }
        }
        later(PAINT_DEADLINE_MS, ::look)
    }

    /** Watches the app's window from the moment its WebView exists. */
    fun watch(activity: AppCompatActivity, webView: WebView) {
        val kept = activity.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
        val window =
            object : Window {
                override fun paintedHeight() = webView.contentHeight

                override fun presence() =
                    when {
                        activity.isFinishing || activity.isDestroyed -> Presence.GONE
                        activity.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED) -> Presence.FRONT
                        else -> Presence.BEHIND
                    }
            }
        val restarts =
            object : Restarts {
                override fun last() = kept.getLong(LAST_RESTART, -1L).takeIf { it >= 0 }

                override fun restart(at: Long) {
                    // Written before the process ends: the next launch has to know this one happened.
                    kept.edit().putLong(LAST_RESTART, at).commit()
                    AppRestart.start(activity)
                }
            }
        start(window, restarts, SystemClock::elapsedRealtime, { delay, run -> webView.postDelayed(run, delay) }) {
            Log.w(TAG, it)
        }
    }
}
