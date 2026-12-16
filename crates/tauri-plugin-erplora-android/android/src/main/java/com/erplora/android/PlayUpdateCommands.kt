package com.erplora.android

import android.app.Activity
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.play.core.appupdate.AppUpdateManagerFactory

/**
 * The plugin's commands for a new version from Google Play ([PlayUpdate]). [PrinterNetworkCommands] extends
 * this class, so [ErploraAndroidPlugin] takes them too. Only Rust calls them, and only in the Play copy:
 * they are in neither `build.rs` nor the default permissions.
 */
abstract class PlayUpdateCommands(private val activity: Activity) : Plugin(activity) {

    private val playUpdate by lazy {
        PlayUpdate(activity, AppUpdateManagerFactory.create(activity), ContextCompat.getMainExecutor(activity))
    }

    /** `playUpdateStatus` — `{ state, version }`, `state` being `none`, `available`, `downloading` or `ready`. */
    @Command
    fun playUpdateStatus(invoke: Invoke) = playUpdate.status { status ->
        invoke.resolve(JSObject().put("state", status.state).put("version", status.version))
    }

    /** `startPlayUpdate` — Play's own window: `{ accepted }`, or a rejection with [UPDATE_FAILED]. */
    @Command
    fun startPlayUpdate(invoke: Invoke) = playUpdate.start { answer ->
        answer.fold({ invoke.resolve(JSObject().put("accepted", it)) }, { invoke.reject(UPDATE_FAILED) })
    }

    /** `restartForPlayUpdate` — Play installs the downloaded version and opens the app again in it. */
    @Command
    fun restartForPlayUpdate(invoke: Invoke) = playUpdate.restart { answer ->
        answer.fold({ invoke.resolve() }, { invoke.reject(UPDATE_FAILED) })
    }

    companion object {
        const val UPDATE_FAILED = "play_update_failed"
    }
}
