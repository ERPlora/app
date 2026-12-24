package com.erplora.android

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

/**
 * Room in the tray for the next notice ([NoticeTray]). [ShareCommands] extends this class, so [ErploraAndroidPlugin]
 * takes it too. Only Rust calls it, from `erplora_notify`: it is in neither `build.rs` nor the default permissions.
 */
abstract class NoticeTrayCommands(private val activity: Activity) : Plugin(activity) {

    /** `makeRoomForNotice` — the app's oldest notices leave the tray before a new one goes out. */
    @Command
    fun makeRoomForNotice(invoke: Invoke) {
        NoticeTray.makeRoom(activity)
        invoke.resolve()
    }
}
