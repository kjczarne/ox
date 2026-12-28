package local.ox.editor

// The flashcards' daily notification (proposal 24). The UI works out, while Ox runs, how many
// cards there will be on each of the next days; the list is kept in the app's preferences. The
// alarm is set for the first of them, and each notification sets it for the next, so that they
// come whether Ox is opened or not, until the list runs out. Set again after a restart or an
// update (BootReceiver). Like the review's (ReviewAlarm), the alarm may come somewhat late.

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import org.json.JSONArray
import org.json.JSONException

object CardsAlarm {
    private const val PREFS = "ox-cards"
    private const val CHANNEL = "flashcards"
    private const val ID = 7302
    const val ACTION_DUE = "local.ox.editor.CARDS_DUE"

    private fun prefs(c: Context) = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /** What is to be said: `[{at, title, text}]`, the soonest first. */
    private fun items(c: Context): JSONArray = try {
        JSONArray(prefs(c).getString("items", "[]"))
    } catch (e: JSONException) {
        JSONArray()
    }

    fun save(c: Context, items: JSONArray) {
        prefs(c).edit().putString("items", items.toString()).apply()
        // None left today: yesterday's or today's notification says something no longer so.
        val soon = System.currentTimeMillis() + 60_000
        if (items.length() == 0 || items.getJSONObject(0).optLong("at") > soon) {
            c.getSystemService(NotificationManager::class.java)?.cancel(ID)
        }
    }

    /** Set the alarm for the first of them (one passed while the phone was off: in a minute). */
    fun schedule(c: Context) {
        val am = c.getSystemService(AlarmManager::class.java) ?: return
        val pi = PendingIntent.getBroadcast(
            c, 0, Intent(c, CardsReceiver::class.java).setAction(ACTION_DUE),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        am.cancel(pi)
        val at = items(c).optJSONObject(0)?.optLong("at") ?: return
        am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, maxOf(at, System.currentTimeMillis() + 60_000), pi)
    }

    /** Show the latest one due, and set the alarm for the next. */
    fun show(c: Context) {
        val now = System.currentTimeMillis()
        val all = items(c)
        val rest = JSONArray()
        var due: org.json.JSONObject? = null
        for (i in 0 until all.length()) {
            val item = all.optJSONObject(i) ?: continue
            if (item.optLong("at") <= now) due = item else rest.put(item)
        }
        prefs(c).edit().putString("items", rest.toString()).apply()
        schedule(c)
        val item = due ?: return
        val nm = c.getSystemService(NotificationManager::class.java) ?: return
        nm.createNotificationChannel(NotificationChannel(CHANNEL, "Flashcards", NotificationManager.IMPORTANCE_DEFAULT).apply {
            description = "How many flashcards are due, once a day"
        })
        val open = PendingIntent.getActivity(
            c, 2,
            Intent(c, MainActivity::class.java).setAction(CapturePlugin.ACTION_CARDS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val n = android.app.Notification.Builder(c, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(item.optString("title", "Ox"))
            .setContentText(item.optString("text", ""))
            .setContentIntent(open)
            .setAutoCancel(true)
            .build()
        try {
            nm.notify(ID, n)
        } catch (e: SecurityException) {
            // Notifications not allowed: Ox still says it when it is open.
        }
    }
}

/** The alarm went off. Not exported: only the alarm reaches it. */
class CardsReceiver : BroadcastReceiver() {
    override fun onReceive(c: Context, intent: Intent) {
        if (intent.action == CardsAlarm.ACTION_DUE) CardsAlarm.show(c)
    }
}
