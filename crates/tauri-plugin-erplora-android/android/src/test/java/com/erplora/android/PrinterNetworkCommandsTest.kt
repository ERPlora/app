package com.erplora.android

import app.tauri.annotation.Command
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import kotlin.test.Test
import kotlin.test.assertEquals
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

    @Test
    fun `the plugin can ask for the location the wifi name needs`() {
        // `requestPermissionForAliases` finds a permission only by an alias `@TauriPlugin` declares;
        // one it does not find is never asked for, and `currentWifi` never answers.
        val declared = ErploraAndroidPlugin::class.java.getAnnotation(TauriPlugin::class.java)!!
            .permissions
            .associate { it.alias to it.strings.toList() }

        for (permission in PrinterNetwork.locationToAsk { false }) {
            assertEquals(listOf(permission), declared[permission], "$permission is not declared on the plugin")
        }
    }

    @Test
    fun `the answer to the location question reaches currentWifi's callback`() {
        // Tauri hands the person's answer to the method named in the request, which it finds by
        // its `@PermissionCallback` on the class or any superclass.
        val callback = PrinterNetworkCommands::class.java
            .getDeclaredMethod(PrinterNetworkCommands.WIFI_NAME_ANSWERED, Invoke::class.java)

        assertTrue(callback.isAnnotationPresent(PermissionCallback::class.java), "${callback.name} is not a permission callback")
    }
}
