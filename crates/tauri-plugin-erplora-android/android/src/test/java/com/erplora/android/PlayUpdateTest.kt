package com.erplora.android

import android.app.Activity
import android.content.ContextWrapper
import com.google.android.play.core.appupdate.testing.FakeAppUpdateManager
import com.google.android.play.core.install.model.InstallErrorCode
import com.google.android.play.core.install.model.InstallStatus
import com.google.android.play.core.install.model.UpdateAvailability
import java.util.concurrent.Executor
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * What Google Play's answer means for the page, and what the app does when Play does not answer.
 *
 * Google's stand-in for Play (`FakeAppUpdateManager`) cannot play an accepted update on the JVM: Play
 * allows an update type only with a `PendingIntent`, which the JVM's stub of Android never makes. Play's
 * window, the download and the restart into the new version take a device with the app from Google Play.
 */
class PlayUpdateTest {

    private val play = FakeAppUpdateManager(ContextWrapper(null))

    /** Runs each answer where it arrives, as the device's main thread does one turn later. */
    private val update = PlayUpdate(Activity(), play, Executor { it.run() })

    private fun status(): PlayUpdateStatus {
        var answer: PlayUpdateStatus? = null
        update.status { answer = it }
        return answer ?: error("no answer")
    }

    private fun start(): Result<Boolean> {
        var answer: Result<Boolean>? = null
        update.start { answer = it }
        return answer ?: error("no answer")
    }

    private fun restart(): Result<Unit> {
        var answer: Result<Unit>? = null
        update.restart { answer = it }
        return answer ?: error("no answer")
    }

    private fun meaning(availability: Int, installStatus: Int, flexibleAllowed: Boolean = true) =
        PlayUpdateStatus.of(availability, installStatus, flexibleAllowed, 1_001_044)

    @Test
    fun `the version is read back from the number Play knows it by`() {
        assertEquals("1.1.43", PlayUpdateStatus.versionName(1_001_043))
        assertEquals("2.0.0", PlayUpdateStatus.versionName(2_000_000))
        assertEquals("1.10.9", PlayUpdateStatus.versionName(1_010_009))
    }

    @Test
    fun `a new version Play offers to download in the background is announced with its number`() {
        assertEquals(
            PlayUpdateStatus("available", "1.1.44"),
            meaning(UpdateAvailability.UPDATE_AVAILABLE, InstallStatus.UNKNOWN),
        )
    }

    @Test
    fun `with no new version there is nothing to say`() {
        for (availability in listOf(UpdateAvailability.UPDATE_NOT_AVAILABLE, UpdateAvailability.UNKNOWN)) {
            assertEquals(PlayUpdateStatus("none", null), meaning(availability, InstallStatus.UNKNOWN))
        }
    }

    @Test
    fun `a new version Play would only install by stopping the app is not announced`() {
        assertEquals(
            PlayUpdateStatus("none", null),
            meaning(UpdateAvailability.UPDATE_AVAILABLE, InstallStatus.UNKNOWN, flexibleAllowed = false),
        )
    }

    @Test
    fun `while Play brings the new version it is downloading`() {
        for (installStatus in listOf(InstallStatus.PENDING, InstallStatus.DOWNLOADING, InstallStatus.INSTALLING)) {
            assertEquals(
                PlayUpdateStatus("downloading", "1.1.44"),
                meaning(UpdateAvailability.DEVELOPER_TRIGGERED_UPDATE_IN_PROGRESS, installStatus),
            )
        }
    }

    @Test
    fun `a downloaded version waits for a restart`() {
        assertEquals(
            PlayUpdateStatus("ready", "1.1.44"),
            meaning(UpdateAvailability.DEVELOPER_TRIGGERED_UPDATE_IN_PROGRESS, InstallStatus.DOWNLOADED),
        )
    }

    @Test
    fun `a download that failed or was cancelled is offered again`() {
        for (installStatus in listOf(InstallStatus.FAILED, InstallStatus.CANCELED)) {
            assertEquals(
                PlayUpdateStatus("available", "1.1.44"),
                meaning(UpdateAvailability.UPDATE_AVAILABLE, installStatus),
            )
        }
    }

    @Test
    fun `the answer of Play's window says whether the person accepted`() {
        assertEquals(true, PlayUpdate.accepted(Activity.RESULT_OK).getOrNull())
        assertEquals(false, PlayUpdate.accepted(Activity.RESULT_CANCELED).getOrNull())
        // `ActivityResult.RESULT_IN_APP_UPDATE_FAILED`: Play could not go on with the update.
        assertTrue(PlayUpdate.accepted(1).isFailure)
    }

    @Test
    fun `with no new version Play has nothing to start nor to install`() {
        assertEquals(PlayUpdateStatus("none", null), status())
        assertEquals(false, start().getOrNull())
        assertFalse(play.isConfirmationDialogVisible)
        assertTrue(restart().isFailure)
        assertFalse(play.isInstallSplashScreenVisible)
    }

    @Test
    fun `when Play cannot answer the page is told nothing and a start or a restart fails`() {
        play.setUpdateAvailable(1_001_044)
        play.setInstallErrorCode(InstallErrorCode.ERROR_API_NOT_AVAILABLE)

        assertEquals(PlayUpdateStatus("none", null), status())
        assertTrue(start().isFailure)
        assertTrue(restart().isFailure)
    }
}
