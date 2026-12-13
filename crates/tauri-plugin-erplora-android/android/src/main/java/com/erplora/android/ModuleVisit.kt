package com.erplora.android

import java.io.IOException

/** What a printer's page answered: its HTTP status, and its body when the form asks for it. */
data class PageReply(val status: Int, val body: String?)

/** What the device brings back from a printer's network: the page and what the module said. */
data class PrinterVisit(val page: String?, val answers: List<String?>)

/** How the device reaches a printer's WiFi module once it is on the printer's network. */
interface ModuleLink {
    /** Posts [form] to the module's settings page. */
    fun post(form: SettingsFormArgs): PageReply

    fun send(text: String)

    /** The next datagram the module sends, or `null` if none comes in time. */
    fun receive(): String?
}

/** Why a printer could not be given the shop's WiFi, under the code Rust branches on. */
class PrinterNetworkFailure(val code: String, message: String, cause: Throwable? = null) :
    Exception(message, cause)

/**
 * What the device does on a printer's own network: post the settings form, then send the module
 * its datagrams in order. The form carries the shop's WiFi key, so no failure repeats it.
 */
object ModuleVisit {
    /** The device could not join the printer's network: not found, or the person said no. */
    const val PRINTER_NETWORK_UNAVAILABLE = "printer_network_unavailable"

    /** The printer did not answer on its network or did not take the settings. */
    const val PRINTER_SETTINGS_NOT_SAVED = "printer_settings_not_saved"

    /** A device answered at the printer's address, but not as the printers the app sets up do. */
    const val PRINTER_NOT_SUPPORTED = "printer_not_supported"

    /** A datagram is lost now and then: one that awaits an answer is sent up to this many times. */
    const val ATTEMPTS = 3

    private const val HTTP_OK = 200

    /** What the module said to each datagram (`null` for none), and the page when the form asks for it. */
    fun run(form: SettingsFormArgs, datagrams: List<DatagramArgs>, link: ModuleLink): PrinterVisit {
        val reply = reach("the printer's settings page could not be reached") { link.post(form) }
        if (reply.status != HTTP_OK) {
            throw PrinterNetworkFailure(PRINTER_NOT_SUPPORTED, "the printer answered HTTP ${reply.status} to its settings")
        }
        val answers = reach("the printer's module could not be reached") { datagrams.map { exchange(it, link) } }
        return PrinterVisit(reply.body.takeIf { form.returnsPage }, answers)
    }

    private fun exchange(datagram: DatagramArgs, link: ModuleLink): String? {
        val attempts = if (datagram.awaitsAnswer) ATTEMPTS else 1
        repeat(attempts) {
            link.send(datagram.text)
            if (!datagram.awaitsAnswer) return null
            link.receive()?.let { return it }
        }
        return null
    }

    private fun <T> reach(failure: String, block: () -> T): T =
        try {
            block()
        } catch (e: IOException) {
            throw PrinterNetworkFailure(PRINTER_SETTINGS_NOT_SAVED, "$failure (${e.javaClass.simpleName})", e)
        }
}
