package com.erplora.android

import android.content.Context
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.wifi.WifiManager
import android.net.wifi.WifiNetworkSpecifier
import android.os.Build
import android.os.PatternMatcher
import androidx.annotation.RequiresApi
import androidx.core.content.ContextCompat
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import org.json.JSONArray
import org.json.JSONObject
import java.io.Closeable
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.SocketTimeoutException
import java.net.URL
import javax.net.ssl.HttpsURLConnection
import java.util.concurrent.atomic.AtomicBoolean

/**
 * A printer's own WiFi network, on Android. Out of the box the printer broadcasts a network of its
 * own that has no internet, so the system never uses it on its own: the app asks for it with a
 * [WifiNetworkSpecifier] (the system asks the person first) and talks to the printer through that
 * [Network] only. Once the work is done the network is let go and the device goes back to its WiFi.
 */
object PrinterNetwork {
    /**
     * How long the system looks for the printer's network, the person included. A printer as
     * shipped only broadcasts it after a button gesture, and then it takes up to about a minute to
     * show up. Past it the system answers `onUnavailable`.
     */
    const val JOIN_TIMEOUT_MS = 75_000

    fun joinable(context: Context): Boolean =
        joinable(Build.VERSION.SDK_INT, context.packageManager.hasSystemFeature(PackageManager.FEATURE_WIFI))

    @JvmStatic
    fun joinable(sdkInt: Int, hasWifi: Boolean): Boolean = hasWifi && sdkInt >= Build.VERSION_CODES.Q

    /** The WiFi the device is on. The system only says it to an app allowed the device's location. */
    fun currentSsid(context: Context): String? {
        val wifi = context.applicationContext.getSystemService(WifiManager::class.java) ?: return null
        return try {
            ssidOf(wifi.connectionInfo?.ssid)
        } catch (e: SecurityException) {
            null
        }
    }

    fun locationToAsk(context: Context): List<String> =
        locationToAsk { ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED }

    /**
     * What to ask for before the WiFi's name can be read: nothing once the precise location is
     * [allowed]. Since Android 12 the precise location is asked for with the approximate one.
     */
    @JvmStatic
    fun locationToAsk(allowed: (String) -> Boolean): List<String> =
        if (allowed(PermissionPolicy.ACCESS_FINE_LOCATION)) {
            emptyList()
        } else {
            listOf(PermissionPolicy.ACCESS_FINE_LOCATION, PermissionPolicy.ACCESS_COARSE_LOCATION)
        }

    /** The system quotes a UTF-8 name, and writes any other in hex or as `<unknown ssid>`. */
    @JvmStatic
    fun ssidOf(raw: String?): String? =
        raw?.takeIf { it.length > 2 && it.startsWith('"') && it.endsWith('"') }?.let { it.substring(1, it.length - 1) }

    fun join(context: Context, invoke: Invoke) {
        // Arguments that do not read are refused without the parser's words, which could repeat the WiFi key.
        val args = try {
            invoke.parseArgs(JoinPrinterNetworkArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("joinPrinterNetwork got arguments it cannot read")
            return
        }
        if (!joinable(context)) {
            invoke.reject("this device cannot join a printer's network", ModuleVisit.PRINTER_NETWORK_UNAVAILABLE)
            return
        }
        val connectivity = context.getSystemService(ConnectivityManager::class.java)
        val hostOn = { network: Network -> PrinterAddress.on(connectivity, network, args.module) }
        val callback = JoinCallback(args, invoke, hostOn) { callback -> runCatching { connectivity.unregisterNetworkCallback(callback) } }
        try {
            connectivity.requestNetwork(request(args), callback, JOIN_TIMEOUT_MS)
        } catch (e: RuntimeException) {
            callback.refuse("the printer's network could not be asked for (${e.javaClass.simpleName})")
        }
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private fun request(args: JoinPrinterNetworkArgs): NetworkRequest {
        val specifier = WifiNetworkSpecifier.Builder().apply {
            if (args.ssidIsPrefix) setSsidPattern(PatternMatcher(args.ssid, PatternMatcher.PATTERN_PREFIX)) else setSsid(args.ssid)
            args.passphrase?.let { setWpa2Passphrase(it) }
        }
        return NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .removeCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .setNetworkSpecifier(specifier.build())
            .build()
    }
}

/**
 * Answers the invoke once: with what the module said, or why the printer's network failed. The
 * work goes off the callback's thread; [release] lets the network request go.
 */
private class JoinCallback(
    private val args: JoinPrinterNetworkArgs,
    private val invoke: Invoke,
    private val hostOn: (Network) -> String,
    release: (JoinCallback) -> Unit,
) : ConnectivityManager.NetworkCallback() {
    private val attempt = JoinAttempt { release(this) }

    override fun onAvailable(network: Network) {
        Thread { attempt.joined { visit(network) } }.start()
    }

    /** Not found in time, or the person said no. */
    override fun onUnavailable() = refuse("the printer's network was not found or not accepted")

    fun refuse(why: String) = attempt.missed { invoke.reject(why, ModuleVisit.PRINTER_NETWORK_UNAVAILABLE) }

    private fun visit(network: Network) {
        try {
            val visit = NetworkModuleLink(network, hostOn(network), args.module.port).use { link ->
                ModuleVisit.run(args.form, args.module.datagrams.toList(), link)
            }
            val answers = JSONArray(visit.answers.map { it ?: JSONObject.NULL })
            invoke.resolve(JSObject().put("answers", answers).put("page", visit.page ?: JSONObject.NULL))
        } catch (e: PrinterNetworkFailure) {
            invoke.reject(e.message, e.code)
        } catch (e: IOException) {
            invoke.reject("the printer's module could not be reached (${e.javaClass.simpleName})", ModuleVisit.PRINTER_SETTINGS_NOT_SAVED)
        } catch (e: RuntimeException) {
            // On this thread an uncaught exception would close the app.
            invoke.reject("the printer's network could not be used (${e.javaClass.simpleName})", ModuleVisit.PRINTER_SETTINGS_NOT_SAVED)
        }
    }
}

/** The printer's module, reached through the printer's network only. */
private class NetworkModuleLink(private val network: Network, host: String, port: Int) : ModuleLink, Closeable {
    private val address = InetSocketAddress(host, port)
    private val socket = DatagramSocket().also {
        network.bindSocket(it)
        it.soTimeout = ANSWER_WINDOW_MS
    }

    override fun post(form: SettingsFormArgs): PageReply {
        val url = URL(form.scheme, address.hostString, form.port, form.path)
        val connection = network.openConnection(url) as HttpURLConnection
        try {
            (connection as? HttpsURLConnection)?.let { PrinterTls.trustThePrinter(it, address.hostString) }
            connection.requestMethod = "POST"
            connection.connectTimeout = HTTP_TIMEOUT_MS
            connection.readTimeout = HTTP_TIMEOUT_MS
            connection.doOutput = true
            form.authorization?.let { connection.setRequestProperty("Authorization", it) }
            connection.setRequestProperty("Content-Type", form.contentType)
            connection.outputStream.use { it.write(form.body.toByteArray(Charsets.UTF_8)) }
            val status = connection.responseCode
            val page = if (status == HttpURLConnection.HTTP_OK && form.returnsPage) {
                connection.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            } else {
                null
            }
            return PageReply(status, page)
        } finally {
            connection.disconnect()
        }
    }

    override fun send(text: String) {
        val bytes = text.toByteArray(Charsets.US_ASCII)
        socket.send(DatagramPacket(bytes, bytes.size, address))
    }

    override fun receive(): String? {
        val packet = DatagramPacket(ByteArray(ANSWER_BYTES), ANSWER_BYTES)
        return try {
            socket.receive(packet)
            String(packet.data, 0, packet.length, Charsets.US_ASCII)
        } catch (e: SocketTimeoutException) {
            null
        }
    }

    override fun close() = socket.close()

    private companion object {
        const val HTTP_TIMEOUT_MS = 10_000
        const val ANSWER_WINDOW_MS = 1_000
        const val ANSWER_BYTES = 512
    }
}

/**
 * One attempt at a printer's network: the invoke is answered once, and the network request is let
 * go on every way out, so the person can try again at once.
 */
internal class JoinAttempt(private val release: () -> Unit) {
    private val answered = AtomicBoolean(false)

    /** The network came up: [visit] runs unless the attempt was already answered, then it is let go. */
    fun joined(visit: () -> Unit) {
        if (!answered.compareAndSet(false, true)) return
        try {
            visit()
        } finally {
            release()
        }
    }

    /** Not found in time, or the person said no: [refuse] runs unless already answered; it is let go. */
    fun missed(refuse: () -> Unit) {
        try {
            if (answered.compareAndSet(false, true)) refuse()
        } finally {
            release()
        }
    }
}
