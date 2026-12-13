package com.erplora.android

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.PermissionCallback
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

/**
 * The settings form of a printer's page, as Rust composes it. Its body carries the shop's WiFi key
 * and its [path] may carry the printer's password. With [returnsPage] the page's answer is brought
 * back for Rust to read.
 */
@InvokeArg
class SettingsFormArgs {
    lateinit var scheme: String
    var port: Int = 0
    lateinit var path: String
    var authorization: String? = null
    lateinit var contentType: String
    lateinit var body: String
    var returnsPage: Boolean = false
}

/** A datagram for the printer's module, and whether the module answers it. */
@InvokeArg
class DatagramArgs {
    lateinit var text: String
    var awaitsAnswer: Boolean = false
}

/**
 * Where the printer's module listens on its network, and what is sent to it in order. Without a
 * [host] it is the one handing out addresses on that network, or [defaultHost] if it does not say.
 */
@InvokeArg
class ModuleArgs {
    var host: String? = null
    lateinit var defaultHost: String
    var port: Int = 0
    var datagrams: Array<DatagramArgs> = emptyArray()
}

/**
 * The network a printer broadcasts after a factory reset, and what to do there: any network whose
 * name starts with [ssid] when [ssidIsPrefix], WPA2 with [passphrase] when there is one.
 */
@InvokeArg
class JoinPrinterNetworkArgs {
    lateinit var ssid: String
    var ssidIsPrefix: Boolean = false
    var passphrase: String? = null
    lateinit var form: SettingsFormArgs
    lateinit var module: ModuleArgs
}

/**
 * The plugin's commands for a printer's own WiFi network ([PrinterNetwork]). Tauri looks for a
 * plugin's commands on its class and on every superclass, so [ErploraAndroidPlugin] takes these by
 * extending this class. Only Rust calls them: they are in neither `build.rs` nor the default
 * permissions.
 */
abstract class PrinterNetworkCommands(private val activity: Activity) : Plugin(activity) {

    /** `joinsPrinterNetworks` — `{ joins }`: whether this device can join a printer's network. */
    @Command
    fun joinsPrinterNetworks(invoke: Invoke) {
        invoke.resolve(JSObject().put("joins", PrinterNetwork.joinable(activity)))
    }

    /**
     * `joinPrinterNetwork` — joins the printer's network, posts the settings there and sends the
     * module its datagrams: `{ answers }`, what the module said to each, `null` for none. Rejects
     * with [ModuleVisit.PRINTER_NETWORK_UNAVAILABLE], [ModuleVisit.PRINTER_SETTINGS_NOT_SAVED] or
     * [ModuleVisit.PRINTER_NOT_SUPPORTED].
     */
    @Command
    fun joinPrinterNetwork(invoke: Invoke) = PrinterNetwork.join(activity, invoke)

    /**
     * `currentWifi` — `{ ssid }` of the WiFi the device is on, absent when the system does not say.
     * Android names it only to an app allowed the location: when that is missing it is asked for,
     * once, and the answer comes after the person's (absent if refused, or if Android no longer asks).
     */
    @Command
    fun currentWifi(invoke: Invoke) {
        val missing = PrinterNetwork.locationToAsk(activity)
        if (missing.isEmpty()) {
            currentWifiAnswered(invoke)
        } else {
            requestPermissionForAliases(missing.toTypedArray(), invoke, WIFI_NAME_ANSWERED)
        }
    }

    /** Tauri calls it by its name, [WIFI_NAME_ANSWERED], once the person answers about the location. */
    @PermissionCallback
    fun currentWifiAnswered(invoke: Invoke) {
        invoke.resolve(JSObject().put("ssid", PrinterNetwork.currentSsid(activity)))
    }

    companion object {
        const val WIFI_NAME_ANSWERED = "currentWifiAnswered"
    }
}
