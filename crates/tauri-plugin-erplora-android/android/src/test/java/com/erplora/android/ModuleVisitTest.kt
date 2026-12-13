package com.erplora.android

import java.io.IOException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * What the device does on a printer's own network once it has joined it: post the settings form,
 * then send the module its datagrams. The network itself only exists on a device; the order, the
 * retries and the failures are decided here, against a fake module.
 */
class ModuleVisitTest {

    private class FakeModule(
        private val status: Int = 200,
        private val answers: ArrayDeque<String?> = ArrayDeque(),
        private val unreachable: Boolean = false,
        private val page: String = "<html>saved</html>",
    ) : ModuleLink {
        val events = mutableListOf<String>()
        var receives = 0

        override fun post(form: SettingsFormArgs): PageReply {
            if (unreachable) throw IOException("connect timed out")
            events += "post ${form.path}"
            return PageReply(status, page.takeIf { form.returnsPage })
        }

        override fun send(text: String) {
            events += "send $text"
        }

        override fun receive(): String? {
            receives++
            return answers.removeFirstOrNull()
        }
    }

    private fun form() = SettingsFormArgs().apply {
        port = 80
        path = "/save_action.html"
        authorization = "Basic YWRtaW46YWRtaW4="
        body = "wifi_ssid=Bar&wifi_key=clave-del-bar"
    }

    private fun datagram(text: String, awaitsAnswer: Boolean) = DatagramArgs().apply {
        this.text = text
        this.awaitsAnswer = awaitsAnswer
    }

    private val restart = listOf(
        datagram("HF-A11ASSISTHREAD", awaitsAnswer = true),
        datagram("+ok", awaitsAnswer = false),
        datagram("AT+Z\r", awaitsAnswer = true),
    )

    @Test
    fun `the settings are posted first and then every datagram is sent in order`() {
        val module = FakeModule(answers = ArrayDeque(listOf("10.10.100.254,A4B039F38318,WF-B30D", "+ok")))

        val visit = ModuleVisit.run(form(), restart, module)

        assertEquals(
            listOf("post /save_action.html", "send HF-A11ASSISTHREAD", "send +ok", "send AT+Z\r"),
            module.events,
        )
        assertEquals(listOf("10.10.100.254,A4B039F38318,WF-B30D", null, "+ok"), visit.answers)
        assertNull(visit.page, "a page the plan did not ask for")
    }

    @Test
    fun `the page that answered the settings is brought back when the plan asks for it`() {
        val module = FakeModule(page = """{"result":"success"}""")
        val asking = form().apply { returnsPage = true }

        val visit = ModuleVisit.run(asking, emptyList(), module)

        assertEquals("""{"result":"success"}""", visit.page)
        assertEquals(listOf("post /save_action.html"), module.events)
    }

    @Test
    fun `a datagram that awaits an answer is sent again until the module answers`() {
        // A datagram is lost now and then.
        val module = FakeModule(answers = ArrayDeque(listOf(null, null, "10.10.100.254,A4B039F38318,WF-B30D")))

        val visit = ModuleVisit.run(form(), restart.take(1), module)

        assertEquals(3, module.events.count { it == "send HF-A11ASSISTHREAD" })
        assertEquals(listOf<String?>("10.10.100.254,A4B039F38318,WF-B30D"), visit.answers)
    }

    @Test
    fun `a datagram the module never answers is given up after its attempts`() {
        val module = FakeModule()

        val visit = ModuleVisit.run(form(), restart.take(1), module)

        assertEquals(ModuleVisit.ATTEMPTS, module.events.count { it == "send HF-A11ASSISTHREAD" })
        assertNull(visit.answers.single())
    }

    @Test
    fun `a datagram that awaits no answer is sent once and not waited for`() {
        val module = FakeModule()

        val visit = ModuleVisit.run(form(), listOf(datagram("+ok", awaitsAnswer = false)), module)

        assertEquals(listOf("post /save_action.html", "send +ok"), module.events)
        assertEquals(0, module.receives)
        assertNull(visit.answers.single())
    }

    @Test
    fun `a settings page that does not take the form is a printer of another family`() {
        // Something answered at the printer's address, but not as these printers do.
        val module = FakeModule(status = 404)

        val failure = assertFailsWith<PrinterNetworkFailure> { ModuleVisit.run(form(), restart, module) }

        assertEquals(ModuleVisit.PRINTER_NOT_SUPPORTED, failure.code)
        assertFalse(module.events.any { it.startsWith("send") }, "restarted with its old settings")
    }

    @Test
    fun `a settings page that cannot be reached did not save the settings`() {
        val module = FakeModule(unreachable = true)

        val failure = assertFailsWith<PrinterNetworkFailure> { ModuleVisit.run(form(), restart, module) }

        assertEquals(ModuleVisit.PRINTER_SETTINGS_NOT_SAVED, failure.code)
    }

    @Test
    fun `a failure never carries the shop wifi key`() {
        for (module in listOf(FakeModule(status = 500), FakeModule(unreachable = true))) {
            val failure = assertFailsWith<PrinterNetworkFailure> { ModuleVisit.run(form(), restart, module) }

            assertTrue(failure.message?.contains("clave-del-bar") == false, "${failure.message}")
        }
    }
}
