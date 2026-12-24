package com.erplora.android

import kotlin.test.Test
import kotlin.test.assertTrue

/** Making room in the tray lives on a superclass of the plugin, where Tauri must still find it. */
class NoticeTrayCommandsTest {

    @Test
    fun `the plugin answers the command that makes room for a notice`() {
        val commands = commandsOf(ErploraAndroidPlugin::class.java)

        assertTrue("makeRoomForNotice" in commands, "makeRoomForNotice is not a command of the plugin: $commands")
        assertTrue("shareFile" in commands, "the share commands are gone: $commands")
    }
}
