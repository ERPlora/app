package com.erplora.android

import android.app.Activity
import android.util.Log
import com.google.android.play.core.appupdate.AppUpdateInfo
import com.google.android.play.core.appupdate.AppUpdateManager
import com.google.android.play.core.appupdate.AppUpdateOptions
import com.google.android.play.core.install.model.AppUpdateType
import com.google.android.play.core.install.model.InstallStatus
import com.google.android.play.core.install.model.UpdateAvailability
import java.util.concurrent.Executor

/** Where a new version from Google Play stands, as the page reads it. */
data class PlayUpdateStatus(val state: String, val version: String?) {
    companion object {
        const val NONE = "none"
        const val AVAILABLE = "available"
        const val DOWNLOADING = "downloading"
        const val READY = "ready"
        val NOTHING = PlayUpdateStatus(NONE, null)

        fun of(info: AppUpdateInfo): PlayUpdateStatus = of(
            info.updateAvailability(),
            info.installStatus(),
            info.isUpdateTypeAllowed(AppUpdateType.FLEXIBLE),
            info.availableVersionCode(),
        )

        // Only the flexible update: the immediate one takes the whole screen until it installs, in the middle of a sale.
        fun of(availability: Int, installStatus: Int, flexibleAllowed: Boolean, versionCode: Int): PlayUpdateStatus {
            val state = when (installStatus) {
                InstallStatus.DOWNLOADED -> READY
                InstallStatus.PENDING, InstallStatus.DOWNLOADING, InstallStatus.INSTALLING -> DOWNLOADING
                else -> if (availability == UpdateAvailability.UPDATE_AVAILABLE && flexibleAllowed) AVAILABLE else NONE
            }
            return if (state == NONE) NOTHING else PlayUpdateStatus(state, versionName(versionCode))
        }

        /** The release build makes the `versionCode` `major*1_000_000 + minor*1_000 + patch`. */
        fun versionName(code: Int): String = "${code / 1_000_000}.${code / 1_000 % 1_000}.${code % 1_000}"
    }
}

/**
 * Google Play's own in-app updates, flexible mode: Play shows its window, downloads while the app is in
 * use and installs only when [restart] is asked for. Every answer is given on [main].
 */
class PlayUpdate(
    private val activity: Activity,
    private val play: AppUpdateManager,
    private val main: Executor,
) {
    /** Play may not answer at all: not installed, no Google account, or this copy is not Play's. */
    fun status(answer: (PlayUpdateStatus) -> Unit) {
        play.appUpdateInfo
            .addOnSuccessListener(main) { answer(PlayUpdateStatus.of(it)) }
            .addOnFailureListener(main) {
                Log.w(TAG, "Google Play did not say whether there is a new version", it)
                answer(PlayUpdateStatus.NOTHING)
            }
    }

    /** `true` once the person accepted in Play's window; `false` if they declined or there is nothing to download. */
    fun start(answer: (Result<Boolean>) -> Unit) {
        play.appUpdateInfo
            .addOnSuccessListener(main) { info ->
                if (PlayUpdateStatus.of(info).state != PlayUpdateStatus.AVAILABLE) {
                    answer(Result.success(false))
                } else {
                    play.startUpdateFlow(info, activity, AppUpdateOptions.defaultOptions(AppUpdateType.FLEXIBLE))
                        .addOnSuccessListener(main) { code -> answer(accepted(code)) }
                        .addOnFailureListener(main) { answer(Result.failure(it)) }
                }
            }
            .addOnFailureListener(main) { answer(Result.failure(it)) }
    }

    /** Play installs the downloaded version and opens the app again in it; with none downloaded, Play refuses. */
    fun restart(answer: (Result<Unit>) -> Unit) {
        play.completeUpdate()
            .addOnSuccessListener(main) { answer(Result.success(Unit)) }
            .addOnFailureListener(main) { answer(Result.failure(it)) }
    }

    companion object {
        private const val TAG = "ErploraPlayUpdate"

        fun accepted(code: Int): Result<Boolean> = when (code) {
            Activity.RESULT_OK -> Result.success(true)
            Activity.RESULT_CANCELED -> Result.success(false)
            else -> Result.failure(IllegalStateException("Google Play could not start the update ($code)"))
        }
    }
}
