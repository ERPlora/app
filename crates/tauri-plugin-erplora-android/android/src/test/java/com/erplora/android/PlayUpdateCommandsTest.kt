package com.erplora.android

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** The commands of an update from Google Play live on a superclass of the plugin, where Tauri must still find them. */
class PlayUpdateCommandsTest {

    @Test
    fun `the plugin answers the commands of an update from Google Play`() {
        val commands = commandsOf(ErploraAndroidPlugin::class.java)

        for (command in listOf("playUpdateStatus", "startPlayUpdate", "restartForPlayUpdate")) {
            assertTrue(command in commands, "$command is not a command of the plugin: $commands")
        }
        assertTrue("joinPrinterNetwork" in commands, "the printer network commands are gone: $commands")
    }

    @Test
    fun `a failed update is refused with the code Rust reads`() {
        assertEquals("play_update_failed", PlayUpdateCommands.UPDATE_FAILED)
    }
}
