package com.erplora.android

import java.io.IOException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** The decisions around joining a printer's network that do not need a device. */
class PrinterNetworkTest {

    @Test
    fun `a printer network is joined from android 10 on a device with wifi`() {
        // `WifiNetworkSpecifier`, which joins a network from inside the app, is Android 10.
        assertTrue(PrinterNetwork.joinable(sdkInt = 29, hasWifi = true))
        assertTrue(PrinterNetwork.joinable(sdkInt = 36, hasWifi = true))
        assertFalse(PrinterNetwork.joinable(sdkInt = 28, hasWifi = true))
        assertFalse(PrinterNetwork.joinable(sdkInt = 36, hasWifi = false))
    }

    @Test
    fun `the printer network is awaited for over a minute`() {
        // After the button gesture that makes a printer broadcast its network, the network takes
        // up to about a minute to show up.
        assertTrue(PrinterNetwork.JOIN_TIMEOUT_MS in 60_000..75_000, "${PrinterNetwork.JOIN_TIMEOUT_MS}")
    }

    @Test
    fun `a network that comes up is visited once and then let go`() {
        var released = 0
        var visits = 0
        val attempt = JoinAttempt { released++ }

        attempt.joined { visits++ }
        attempt.joined { visits++ }

        assertEquals(1, visits)
        assertEquals(1, released)
    }

    @Test
    fun `a network that is not found is refused once and let go`() {
        // Not there in time, or the person said no: the system answers `onUnavailable`.
        var released = 0
        var refusals = 0
        val attempt = JoinAttempt { released++ }

        attempt.missed { refusals++ }

        assertEquals(1, refusals)
        assertEquals(1, released)
    }

    @Test
    fun `a refusal after the visit started does not answer twice`() {
        var refusals = 0
        val attempt = JoinAttempt {}

        attempt.joined {}
        attempt.missed { refusals++ }

        assertEquals(0, refusals)
    }

    @Test
    fun `a visit that fails still lets the network go`() {
        var released = 0
        val attempt = JoinAttempt { released++ }

        assertFailsWith<IOException> { attempt.joined { throw IOException("socket closed") } }

        assertEquals(1, released)
    }

    @Test
    fun `the name of the wifi the device is on comes without its quotes`() {
        assertEquals("Bar Pepe", PrinterNetwork.ssidOf("\"Bar Pepe\""))
    }

    @Test
    fun `the wifi name asks for the precise location together with the approximate one`() {
        // Android names the WiFi only to an app allowed the precise location. Since Android 12 a
        // request for the precise one alone is ignored, and the person may still pick the
        // approximate one, which does not name the WiFi: then it is asked for again.
        val both = listOf(PermissionPolicy.ACCESS_FINE_LOCATION, PermissionPolicy.ACCESS_COARSE_LOCATION)

        assertEquals(both, PrinterNetwork.locationToAsk { false })
        assertEquals(both, PrinterNetwork.locationToAsk { it == PermissionPolicy.ACCESS_COARSE_LOCATION })
    }

    @Test
    fun `the wifi name is read without asking once the precise location is allowed`() {
        assertEquals(emptyList(), PrinterNetwork.locationToAsk { it == PermissionPolicy.ACCESS_FINE_LOCATION })
        assertEquals(emptyList(), PrinterNetwork.locationToAsk { true })
    }

    @Test
    fun `a wifi name the system does not say is no name`() {
        // Without the device's location the system answers `<unknown ssid>`; a name that is not
        // UTF-8 comes as hex, without quotes.
        for (unknown in listOf(null, "<unknown ssid>", "\"\"", "", "42617220c3a9")) {
            assertNull(PrinterNetwork.ssidOf(unknown), "$unknown")
        }
    }
}
