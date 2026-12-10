package com.erplora.android

import com.erplora.android.BlankWindowRescue.Presence
import com.erplora.android.BlankWindowRescue.Verdict
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class BlankWindowRescueTest {
    private val minute = 60_000L

    @Test
    fun a_window_that_painted_is_left_alone() {
        for (presence in Presence.values()) {
            assertEquals(Verdict.DONE, BlankWindowRescue.decide(1, presence, now = 0, lastRestart = null))
        }
    }

    @Test
    fun a_window_that_is_gone_is_not_watched_any_more() {
        assertEquals(Verdict.DONE, BlankWindowRescue.decide(0, Presence.GONE, now = 0, lastRestart = null))
    }

    /** Nobody is looking at it, and bringing the app back to the front unasked would be worse. */
    @Test
    fun a_blank_window_behind_another_app_is_looked_at_again_later() {
        assertEquals(Verdict.LOOK_AGAIN, BlankWindowRescue.decide(0, Presence.BEHIND, now = 0, lastRestart = null))
    }

    @Test
    fun a_blank_window_in_front_restarts_the_app() {
        assertEquals(Verdict.RESTART, BlankWindowRescue.decide(0, Presence.FRONT, now = 5 * minute, lastRestart = null))
    }

    /** If a restart did not help, restarting in a loop would not either. */
    @Test
    fun a_second_restart_waits_for_the_spacing() {
        val restarted = 100 * minute
        assertEquals(
            Verdict.LEAVE_IT,
            BlankWindowRescue.decide(0, Presence.FRONT, now = restarted + 9 * minute, lastRestart = restarted),
        )
        assertEquals(
            Verdict.RESTART,
            BlankWindowRescue.decide(
                0,
                Presence.FRONT,
                now = restarted + BlankWindowRescue.RESTART_SPACING_MS,
                lastRestart = restarted,
            ),
        )
    }

    /** The clock counts from the last boot: a restart "after now" happened before a reboot. */
    @Test
    fun a_restart_from_before_a_reboot_does_not_hold_the_next_one() {
        assertEquals(
            Verdict.RESTART,
            BlankWindowRescue.decide(0, Presence.FRONT, now = minute, lastRestart = 100 * minute),
        )
    }

    private class Device(var painted: Int = 0, var presence: Presence = Presence.FRONT) :
        BlankWindowRescue.Window,
        BlankWindowRescue.Restarts {
        var now = 0L
        var last: Long? = null
        val restartedAt = mutableListOf<Long>()
        val pending = mutableListOf<Pair<Long, () -> Unit>>()
        val logged = mutableListOf<String>()

        override fun paintedHeight() = painted

        override fun presence() = presence

        override fun last() = last

        override fun restart(at: Long) {
            restartedAt += at
        }

        fun watch() = BlankWindowRescue.start(this, this, { now }, { delay, run -> pending += delay to run }, { logged += it })

        /** Lets the next look run, as the main thread would once its delay is over. */
        fun elapse() {
            val (delay, run) = pending.removeAt(0)
            now += delay
            run()
        }
    }

    @Test
    fun nothing_is_decided_before_the_deadline() {
        val device = Device()
        device.watch()
        assertEquals(listOf(BlankWindowRescue.PAINT_DEADLINE_MS), device.pending.map { it.first })
        assertTrue(device.restartedAt.isEmpty())
    }

    @Test
    fun a_window_painted_by_the_deadline_is_not_looked_at_again() {
        val device = Device(painted = 800)
        device.watch()
        device.elapse()
        assertTrue(device.restartedAt.isEmpty())
        assertTrue(device.pending.isEmpty())
    }

    @Test
    fun a_window_still_blank_at_the_deadline_restarts_the_app_once() {
        val device = Device()
        device.watch()
        device.elapse()
        assertEquals(listOf(BlankWindowRescue.PAINT_DEADLINE_MS), device.restartedAt)
        assertTrue(device.pending.isEmpty())
        assertEquals(1, device.logged.size)
    }

    @Test
    fun a_blank_window_behind_is_restarted_once_it_comes_to_the_front() {
        val device = Device(presence = Presence.BEHIND)
        device.watch()
        device.elapse()
        assertTrue(device.restartedAt.isEmpty())
        device.presence = Presence.FRONT
        device.elapse()
        assertEquals(listOf(2 * BlankWindowRescue.PAINT_DEADLINE_MS), device.restartedAt)
    }

    @Test
    fun a_blank_window_right_after_a_restart_is_left_and_said() {
        val device = Device()
        device.last = 0
        device.watch()
        device.elapse()
        assertTrue(device.restartedAt.isEmpty())
        assertTrue(device.pending.isEmpty())
        assertEquals(1, device.logged.size)
    }
}
