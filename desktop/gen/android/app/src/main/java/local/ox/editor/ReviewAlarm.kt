package local.ox.editor

// The review's notification (proposal 8): kept in the app's preferences, set as an alarm, and
// set again after the phone restarts (BootReceiver) or the app is updated. The alarm may come
// up to an hour late (it is not an exact alarm: Android delivers it within a window), which a
// weekly review allows.

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

object ReviewAlarm {
    private const val PREFS = "ox-review"
    private const val CHANNEL = "review"
    private const val ID = 7301
    const val ACTION_DUE = "local.ox.editor.REVIEW_DUE"

    private fun prefs(c: Context) = c.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    fun save(c: Context, at: Long, title: String, text: String) {
        prefs(c).edit().putLong("at", at).putString("title", title).putString("text", text).apply()
    }

    private fun alarm(c: Context): PendingIntent = PendingIntent.getBroadcast(
        c, 0, Intent(c, ReviewReceiver::class.java).setAction(ACTION_DUE),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /** Set the alarm for the time saved (one passed while the phone was off: in a minute). */
    fun schedule(c: Context) {
        val at = prefs(c).getLong("at", 0L)
        val am = c.getSystemService(AlarmManager::class.java) ?: return
        val pi = alarm(c)
        am.cancel(pi)
        if (at > 0) am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, maxOf(at, System.currentTimeMillis() + 60_000), pi)
    }

    fun show(c: Context) {
        val p = prefs(c)
        if (p.getLong("at", 0L) <= 0) return
        p.edit().putLong("at", 0L).apply()
        val nm = c.getSystemService(NotificationManager::class.java) ?: return
        nm.createNotificationChannel(NotificationChannel(CHANNEL, "Review", NotificationManager.IMPORTANCE_DEFAULT).apply {
            description = "When a review of the inbox is due"
        })
        val open = PendingIntent.getActivity(
            c, 1,
            Intent(c, MainActivity::class.java).setAction(CapturePlugin.ACTION_REVIEW).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val n = android.app.Notification.Builder(c, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(p.getString("title", "Ox") ?: "Ox")
            .setContentText(p.getString("text", "") ?: "")
            .setContentIntent(open)
            .setAutoCancel(true)
            .build()
        try {
            nm.notify(ID, n)
        } catch (e: SecurityException) {
            // Notifications not allowed: the status bar in Ox still says a review is due.
        }
    }
}

/** The alarm went off: the notification. Not exported: only the alarm reaches it. */
class ReviewReceiver : BroadcastReceiver() {
    override fun onReceive(c: Context, intent: Intent) {
        if (intent.action == ReviewAlarm.ACTION_DUE) ReviewAlarm.show(c)
    }
}

/** The phone restarted, or Ox was updated: alarms are gone, so set it again. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(c: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_BOOT_COMPLETED || intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) {
            ReviewAlarm.schedule(c)
            CardsAlarm.schedule(c)
        }
    }
}
