package local.ox.editor

// Ways into Ox's inbox on Android (proposal 8), asked for by desktop/src/lib.rs:
// - Ox is a share target: text, links and pictures shared from other apps wait here until the
//   UI asks (`pending`), which opens the capture box with them;
// - the launcher's Capture shortcut opens the capture box, and its Review shortcut the review;
// - the review's notification: the UI says when the next review is due (`schedule`), and
//   ReviewAlarm shows the system's notification then, whether Ox is open or not;
// - the flashcards' daily notification (proposal 24): `scheduleCards` and `pendingCards`, with
//   CardsAlarm.

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import android.util.Base64
import android.webkit.MimeTypeMap
import android.webkit.WebView
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONArray

@TauriPlugin
class CapturePlugin(private val activity: Activity) : Plugin(activity) {
    private val shared = mutableListOf<JSObject>()
    private var open = false
    private var review = false
    private var cards = false

    override fun load(webView: WebView) {
        take(activity.intent)
    }

    override fun onNewIntent(intent: Intent) {
        take(intent)
    }

    private fun take(intent: Intent?) {
        when (intent?.action) {
            Intent.ACTION_SEND -> shared.add(read(intent))
            ACTION_CAPTURE -> open = true
            ACTION_REVIEW -> review = true
            ACTION_CARDS -> cards = true
            else -> return
        }
        // Taken: the activity's intent is not taken again (when the page loads again, say).
        activity.intent = Intent(activity, activity.javaClass).setAction(Intent.ACTION_MAIN)
    }

    /** What was shared: its text (a subject and text, a link), and a picture or file. */
    private fun read(intent: Intent): JSObject {
        val item = JSObject()
        val text = listOfNotNull(
            intent.getStringExtra(Intent.EXTRA_SUBJECT),
            intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString(),
        ).map { it.trim() }.filter { it.isNotEmpty() }.distinct().joinToString("\n")
        if (text.isNotEmpty()) item.put("text", text)
        val uri: Uri? = if (Build.VERSION.SDK_INT >= 33) {
            intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(Intent.EXTRA_STREAM)
        }
        if (uri != null) {
            try {
                val resolver = activity.contentResolver
                val mime = resolver.getType(uri) ?: intent.type ?: "application/octet-stream"
                var name: String? = null
                resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) name = c.getString(0)
                }
                val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime)
                    ?: name?.substringAfterLast('.', "")?.takeIf { it.isNotEmpty() }
                    ?: "bin"
                val bytes = resolver.openInputStream(uri)?.use { it.readBytes() }
                if (bytes != null && bytes.size <= MAX_BYTES) {
                    item.put("data", Base64.encodeToString(bytes, Base64.NO_WRAP))
                    item.put("ext", ext)
                    item.put("mime", mime)
                    item.put("name", name ?: "shared.$ext")
                }
            } catch (e: Exception) {
                // Not readable: the text alone.
            }
        }
        return item
    }

    /** What was shared, and whether a shortcut or the notification opened Ox, since last asked. */
    @Command
    fun pending(invoke: Invoke) {
        val ret = JSObject()
        val list = JSArray()
        shared.forEach { list.put(it) }
        ret.put("shared", list)
        ret.put("open", open)
        ret.put("review", review)
        shared.clear()
        open = false
        review = false
        invoke.resolve(ret)
    }

    /** The review's notification at `at` (ms since 1970; null or 0: none). */
    @Command
    fun schedule(invoke: Invoke) {
        val args = invoke.getArgs()
        val at = if (args.isNull("at")) 0L else args.optLong("at", 0L)
        ReviewAlarm.save(activity, at, args.optString("title", "Ox"), args.optString("text", ""))
        ReviewAlarm.schedule(activity)
        if (at > 0) askToNotify()
        invoke.resolve(JSObject())
    }

    /** The flashcards' notifications, `items: [{at, title, text}]`, in place of those before. */
    @Command
    fun scheduleCards(invoke: Invoke) {
        val items = invoke.getArgs().optJSONArray("items") ?: JSONArray()
        CardsAlarm.save(activity, items)
        CardsAlarm.schedule(activity)
        if (items.length() > 0) askToNotify()
        invoke.resolve(JSObject())
    }

    /** Whether the flashcards' notification opened Ox, since last asked. */
    @Command
    fun pendingCards(invoke: Invoke) {
        val ret = JSObject()
        ret.put("cards", cards)
        cards = false
        invoke.resolve(ret)
    }

    /** Ask once for leave to show notifications (Android 13 and later). */
    private fun askToNotify() {
        if (Build.VERSION.SDK_INT >= 33 && !asked &&
            activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            asked = true
            activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 7301)
        }
    }

    companion object {
        const val ACTION_CAPTURE = "local.ox.editor.CAPTURE"
        const val ACTION_REVIEW = "local.ox.editor.REVIEW"
        const val ACTION_CARDS = "local.ox.editor.CARDS"
        const val MAX_BYTES = 25 * 1024 * 1024
        private var asked = false
    }
}
