package com.erplora.android

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.util.Log

/**
 * Opens the app again in a new process, the way that brought a blank window back on the tablets
 * where it happened: the app goes to the background with its state kept, its process ends, and
 * the same task is brought back to the front.
 *
 * A fresh launch is not enough there: right after a force stop, a launch in a new task leaves the
 * app "stopped" for the system, which keeps refusing the WebView's renderer. Bringing an existing
 * task back clears that.
 */
object AppRestart {
    /** Time for the app's activity to stop behind [RestartActivity] and hand its state to the system. */
    const val STOP_GRACE_MS = 2_000L

    const val EXTRA_APP_PID = "com.erplora.android.APP_PID"

    private const val TAG = "erplora"

    fun start(activity: Activity) {
        val restart =
            Intent(activity, RestartActivity::class.java)
                .putExtra(EXTRA_APP_PID, Process.myPid())
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION)
        activity.startActivity(restart)
    }

    fun steps(endApp: () -> Unit, openApp: () -> Boolean, leave: () -> Unit, log: (String) -> Unit) {
        endApp()
        if (!openApp()) log("the app has no launch screen to open again after its restart")
        leave()
    }

    internal fun log(message: String) {
        Log.w(TAG, message)
    }
}

/** Runs in a process and a task of its own (plugin manifest), so it outlives the app it restarts. */
class RestartActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val appPid = intent.getIntExtra(AppRestart.EXTRA_APP_PID, 0)
        Handler(Looper.getMainLooper()).postDelayed({
            AppRestart.steps(
                endApp = { if (appPid > 0) Process.killProcess(appPid) },
                openApp = {
                    val launch = packageManager.getLaunchIntentForPackage(packageName)
                    launch?.let(::startActivity)
                    launch != null
                },
                leave = {
                    finish()
                    Process.killProcess(Process.myPid())
                },
                log = AppRestart::log,
            )
        }, AppRestart.STOP_GRACE_MS)
    }
}
