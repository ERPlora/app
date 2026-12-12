package com.erplora.android

import kotlin.test.Test
import kotlin.test.assertEquals

/** Where the printer's module is spoken to on its own network. */
class PrinterAddressTest {

    @Test
    fun `the printer is spoken to at the address given by hand`() {
        assertEquals("192.168.4.1", PrinterAddress.of("192.168.4.1", "10.10.100.254", "10.10.100.254", "10.10.100.254"))
    }

    @Test
    fun `without an address the printer is the one handing out addresses on its network`() {
        assertEquals("192.168.4.1", PrinterAddress.of(null, "192.168.4.1", "10.0.0.1", "10.10.100.254"))
        assertEquals("10.0.0.1", PrinterAddress.of(null, null, "10.0.0.1", "10.10.100.254"))
        assertEquals("10.10.100.254", PrinterAddress.of(null, null, null, "10.10.100.254"))
    }
}
