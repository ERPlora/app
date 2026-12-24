package com.erplora.android

import android.app.Notification
import android.app.NotificationManager
import android.content.Context

/** A notice of the app in the system tray: its number, its tag, when Android showed it and whether it is a summary. */
data class TrayNotice(val id: Int, val tag: String?, val postedAt: Long, val isGroupSummary: Boolean)

/**
 * Android shows at most 50 notices of one app at a time and drops every new one past that without a word
 * (`MAX_PACKAGE_NOTIFICATIONS` of its notification service). The app posts one notice per kitchen order or e-mail and
 * none leaves on its own, so a tablet nobody cleared stopped notifying. Before each notice goes out, the oldest
 * leave the tray: the newest is always the one that shows, as in a messaging app.
 */
object NoticeTray {
    /**
     * The app's notices in the tray once the new one is out. Below Android's 50: the summary Android adds counts
     * towards them, and so do notices still on their way, which the tray does not list yet.
     */
    const val KEEP = 40

    /** The notices that leave before a new one goes out: the oldest Android showed. Its own summaries stay. */
    fun toRetire(shown: List<TrayNotice>): List<TrayNotice> {
        val notices = shown.filterNot { it.isGroupSummary }.sortedBy { it.postedAt }
        return notices.take((notices.size - (KEEP - 1)).coerceAtLeast(0))
    }

    /** Makes room for the next notice in the tray Android keeps for this app. */
    fun makeRoom(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        val shown = manager.activeNotifications.map {
            TrayNotice(it.id, it.tag, it.postTime, it.notification.flags and Notification.FLAG_GROUP_SUMMARY != 0)
        }
        for (notice in toRetire(shown)) manager.cancel(notice.tag, notice.id)
    }
}
