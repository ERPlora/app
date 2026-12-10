package com.erplora.android

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class AppRestartTest {
    /**
     * Opened while its old process is still alive, the app would come back to that process and its
     * blank window; leaving first would end the restart before it opened anything.
     */
    @Test
    fun the_app_ends_before_it_opens_again_and_the_restart_leaves_last() {
        val done = mutableListOf<String>()
        AppRestart.steps(
            endApp = { done += "end" },
            openApp = {
                done += "open"
                true
            },
            leave = { done += "leave" },
            log = { done += "log" },
        )
        assertEquals(listOf("end", "open", "leave"), done)
    }

    @Test
    fun an_app_that_cannot_be_opened_is_said_and_the_restart_still_leaves() {
        val done = mutableListOf<String>()
        val logged = mutableListOf<String>()
        AppRestart.steps(
            endApp = { done += "end" },
            openApp = { false },
            leave = { done += "leave" },
            log = { logged += it },
        )
        assertEquals(listOf("end", "leave"), done)
        assertTrue(logged.single().isNotBlank())
    }
}
