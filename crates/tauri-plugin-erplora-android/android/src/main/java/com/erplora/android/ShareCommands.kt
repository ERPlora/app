package com.erplora.android

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import androidx.activity.result.ActivityResult
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

/** A file the shell staged in the app's cache, and the name the person will see it under. */
@InvokeArg
class ShareFileArgs {
    lateinit var sourcePath: String
    lateinit var name: String
}

/**
 * The system's share menu with a file. [PlayUpdateCommands] extends this class, so [ErploraAndroidPlugin] takes
 * it too. Only Rust calls it: it is in neither `build.rs` nor the default permissions.
 */
abstract class ShareCommands(private val activity: Activity) : Plugin(activity) {

    private var sharing = false
    private var leftTheApp = false

    /** `shareFile` — `{ shared }`, `false` when the menu was closed without choosing where. */
    @Command
    fun shareFile(invoke: Invoke) {
        val chooser = try {
            val args = invoke.parseArgs(ShareFileArgs::class.java)
            Intent.createChooser(sendIntent(File(args.sourcePath), args.name), null)
        } catch (e: Exception) {
            invoke.reject(e.message ?: e.toString(), e)
            return
        }
        sharing = true
        leftTheApp = false
        startActivityForResult(invoke, chooser, MENU_CLOSED)
    }

    // The menu is a sheet over this activity; the app chosen in it is not.
    override fun onStop() {
        if (sharing) leftTheApp = true
    }

    @ActivityCallback
    fun shareMenuClosed(invoke: Invoke, result: ActivityResult) {
        sharing = false
        invoke.resolve(JSObject().put("shared", wasShared(result.resultCode, leftTheApp)))
    }

    private fun sendIntent(file: File, name: String): Intent {
        val uri = FileProvider.getUriForFile(activity, authorityFor(activity.packageName), file)
        return Intent(Intent.ACTION_SEND)
            .setType(DownloadPublisher.mimeTypeOf(name))
            .putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            // The menu's preview and the read grant travel with the clip, not with the extra.
            .also { it.clipData = ClipData.newRawUri(name, uri) }
    }

    companion object {
        const val MENU_CLOSED = "shareMenuClosed"

        /** The provider the app's manifest declares as `${applicationId}.fileprovider`, over its cache. */
        fun authorityFor(packageName: String) = "$packageName.fileprovider"

        fun wasShared(resultCode: Int, leftTheApp: Boolean) = resultCode != Activity.RESULT_CANCELED || leftTheApp
    }
}
