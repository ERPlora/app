package com.erplora.android

import app.tauri.annotation.Command
import kotlin.test.Test
import kotlin.test.assertTrue

/**
 * The printer network commands live on the plugin's superclass. Tauri reaches them only because it
 * looks for `@Command` on the plugin's class and every superclass: this walks the hierarchy the
 * same way, so a command that stops being reachable fails here instead of on a device.
 */
class PrinterNetworkCommandsTest {

    private fun commandsOf(plugin: Class<*>): Set<String> {
        val names = mutableSetOf<String>()
        var cursor: Class<*>? = plugin
        while (cursor != null && cursor != Any::class.java) {
            names += cursor.declaredMethods.filter { it.isAnnotationPresent(Command::class.java) }.map { it.name }
            cursor = cursor.superclass
        }
        return names
    }

    @Test
    fun `the plugin answers the printer network commands`() {
        val commands = commandsOf(ErploraAndroidPlugin::class.java)

        for (command in listOf("joinsPrinterNetworks", "joinPrinterNetwork", "currentWifi")) {
            assertTrue(command in commands, "$command is not a command of the plugin: $commands")
        }
        assertTrue("takeNoticeTap" in commands, "the plugin's own commands are gone: $commands")
    }
}
