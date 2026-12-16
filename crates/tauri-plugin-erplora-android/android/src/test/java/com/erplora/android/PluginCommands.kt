package com.erplora.android

import app.tauri.annotation.Command

/** The commands Tauri finds on [plugin]: it looks for `@Command` on the plugin's class and every superclass. */
fun commandsOf(plugin: Class<*>): Set<String> {
    val names = mutableSetOf<String>()
    var cursor: Class<*>? = plugin
    while (cursor != null && cursor != Any::class.java) {
        names += cursor.declaredMethods.filter { it.isAnnotationPresent(Command::class.java) }.map { it.name }
        cursor = cursor.superclass
    }
    return names
}
