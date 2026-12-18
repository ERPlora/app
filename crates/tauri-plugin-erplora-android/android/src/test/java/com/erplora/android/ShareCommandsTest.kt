package com.erplora.android

import android.app.Activity
import app.tauri.annotation.ActivityCallback
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Sharing a file through the system's share menu, from a superclass of the plugin. */
class ShareCommandsTest {

    @Test
    fun `the plugin answers the share command`() {
        val commands = commandsOf(ErploraAndroidPlugin::class.java)

        assertTrue("shareFile" in commands, "shareFile is not a command of the plugin: $commands")
        assertTrue("playUpdateStatus" in commands, "the Google Play commands are gone: $commands")
    }

    @Test
    fun `the closed menu reaches the callback the command names`() {
        val callbacks = activityCallbacksOf(ErploraAndroidPlugin::class.java)

        assertTrue(ShareCommands.MENU_CLOSED in callbacks, "no @ActivityCallback ${ShareCommands.MENU_CLOSED}: $callbacks")
    }

    @Test
    fun `the file goes out through the app's own file provider`() {
        assertEquals("com.erplora.app.pre.fileprovider", ShareCommands.authorityFor("com.erplora.app.pre"))
    }

    @Test
    fun `closing the menu without choosing is not a share`() {
        assertFalse(ShareCommands.wasShared(Activity.RESULT_CANCELED, leftTheApp = false))
    }

    @Test
    fun `an app chosen in the menu covers this one, and that is a share`() {
        assertTrue(ShareCommands.wasShared(Activity.RESULT_CANCELED, leftTheApp = true))
    }

    @Test
    fun `an app that answers OK has shared`() {
        assertTrue(ShareCommands.wasShared(Activity.RESULT_OK, leftTheApp = false))
    }

    private fun activityCallbacksOf(plugin: Class<*>): Set<String> {
        val names = mutableSetOf<String>()
        var cursor: Class<*>? = plugin
        while (cursor != null && cursor != Any::class.java) {
            names += cursor.declaredMethods.filter { it.isAnnotationPresent(ActivityCallback::class.java) }.map { it.name }
            cursor = cursor.superclass
        }
        return names
    }
}
