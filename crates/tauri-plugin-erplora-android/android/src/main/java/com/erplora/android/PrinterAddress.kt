package com.erplora.android

import android.net.ConnectivityManager
import android.net.Network
import android.os.Build
import java.net.Inet4Address
import java.net.InetAddress

/** Where the printer's module is spoken to on its own network. */
object PrinterAddress {
    /**
     * The address given by hand, else the one handing out addresses on the printer's network (the
     * printer itself), else [default].
     */
    @JvmStatic
    fun of(given: String?, dhcpServer: String?, gateway: String?, default: String): String =
        given ?: dhcpServer ?: gateway ?: default

    /** [of] with what [network] says about itself. */
    fun on(connectivity: ConnectivityManager, network: Network, module: ModuleArgs): String {
        val link = connectivity.getLinkProperties(network)
        val dhcpServer = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) link?.dhcpServerAddress else null
        val gateway = link?.routes?.firstOrNull { it.isDefaultRoute && it.hasGateway() }?.gateway
        return of(module.host, ipv4Of(dhcpServer), ipv4Of(gateway), module.defaultHost)
    }

    private fun ipv4Of(address: InetAddress?): String? =
        (address as? Inet4Address)?.takeUnless { it.isAnyLocalAddress }?.hostAddress
}
