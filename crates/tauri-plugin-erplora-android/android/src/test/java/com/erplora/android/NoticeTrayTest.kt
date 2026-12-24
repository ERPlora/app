package com.erplora.android

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * Android shows at most 50 notices of one app at a time and drops every new one past that without a word. The app
 * posts one notice per kitchen order or e-mail and none leaves on its own, so a tablet nobody cleared went silent:
 * before each notice goes out, the oldest leave the tray and the newest is always the one that shows.
 */
class NoticeTrayTest {

    private val androidCap = 50

    private fun notice(id: Int, postedAt: Long) = TrayNotice(id, tag = null, postedAt = postedAt, isGroupSummary = false)

    /** The summary Android adds on its own once an app has four notices: it counts towards the 50. */
    private val androidSummary = TrayNotice(Int.MAX_VALUE, tag = "ranker_group", postedAt = 1L, isGroupSummary = true)

    /** [count] notices, posted one second apart from [firstAt], handed over in no particular order. */
    private fun tray(count: Int, firstAt: Long = 1_000L): List<TrayNotice> =
        (0 until count).map { notice(id = 100 + it, postedAt = firstAt + it * 1_000L) }.shuffled(java.util.Random(7))

    @Test
    fun `a tray with room keeps every notice`() {
        assertEquals(emptyList(), NoticeTray.toRetire(tray(NoticeTray.KEEP - 1)))
        assertEquals(emptyList(), NoticeTray.toRetire(emptyList()))
    }

    @Test
    fun `a full tray lets the oldest notice go so the new one fits`() {
        val shown = tray(NoticeTray.KEEP)

        assertEquals(listOf(shown.minBy { it.postedAt }), NoticeTray.toRetire(shown))
    }

    @Test
    fun `the oldest go by the time Android showed them, not by their number`() {
        // The number is the page's: a reopened page numbers from its own clock, so a low number is not an old notice.
        val newest = notice(id = 1, postedAt = 9_000_000L)
        val oldest = notice(id = 999_999, postedAt = 1L)
        val shown = tray(NoticeTray.KEEP - 2, firstAt = 5_000L) + newest + oldest

        assertEquals(listOf(oldest), NoticeTray.toRetire(shown))
    }

    @Test
    fun `a tray Android already filled goes back under its cap with room to spare`() {
        // What the tablet had: 49 notices of the app and the summary Android added, 50 in all.
        val shown = tray(androidCap - 1) + androidSummary

        val retired = NoticeTray.toRetire(shown)

        val oldestFirst = shown.filterNot { it.isGroupSummary }.sortedBy { it.postedAt }
        assertEquals(oldestFirst.take(androidCap - NoticeTray.KEEP), retired)
        val afterTheNewOne = shown.size - retired.size + 1
        assertTrue(afterTheNewOne < androidCap, "$afterTheNewOne notices once the new one is out: Android drops it at $androidCap")
    }

    @Test
    fun `the summary Android adds never leaves and does not take a notice's place`() {
        val shown = listOf(androidSummary) + tray(NoticeTray.KEEP)

        val retired = NoticeTray.toRetire(shown)

        assertEquals(1, retired.size)
        assertTrue(retired.none { it.isGroupSummary }, "$retired")
    }
}
