package local.ox.editor

// All files access for Ox (desktop/src/lib.rs asks through this plugin): the vault is a folder
// in shared storage, kept up to date by a sync app, and reading it as a folder needs Android's
// MANAGE_EXTERNAL_STORAGE permission, which the user grants on a settings page.

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.Settings
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@TauriPlugin
class StoragePlugin(private val activity: Activity) : Plugin(activity) {
    /** Whether Ox may read and write shared storage. */
    @Command
    fun status(invoke: Invoke) {
        val ret = JSObject()
        ret.put("granted", Environment.isExternalStorageManager())
        invoke.resolve(ret)
    }

    /** Open the settings page where All files access is granted to Ox. */
    @Command
    fun request(invoke: Invoke) {
        try {
            activity.startActivity(
                Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + activity.packageName))
            )
        } catch (e: Exception) {
            activity.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
        }
        invoke.resolve(JSObject())
    }
}
