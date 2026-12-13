package com.erplora.android

import java.security.GeneralSecurityException
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager

/**
 * The HTTPS of a printer's own settings page. Epson's printers present a certificate they signed
 * themselves, which no authority vouches for, so the system refuses it. It is accepted only on the
 * one connection the app opens through the printer's own network (which the app joined with the
 * printer's password), and only as a lone certificate signed by its own key, from the address the
 * app connected to. Nothing else in the app trusts it.
 */
object PrinterTls {
    fun trustThePrinter(connection: HttpsURLConnection, host: String) {
        val context = SSLContext.getInstance("TLS").apply { init(null, arrayOf(SelfSignedOnly), null) }
        connection.sslSocketFactory = context.socketFactory
        connection.hostnameVerifier = hostnameVerifier(host)
    }

    /** A self-signed certificate names no address of its own: the page is taken from [host] only. */
    fun hostnameVerifier(host: String): HostnameVerifier = HostnameVerifier { hostname, _ -> hostname == host }

    object SelfSignedOnly : X509TrustManager {
        override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
            val certificate = chain?.singleOrNull()
                ?: throw CertificateException("the printer presented ${chain?.size ?: 0} certificates, not one of its own")
            try {
                certificate.verify(certificate.publicKey)
            } catch (e: GeneralSecurityException) {
                throw CertificateException("the printer's certificate is not signed by its own key", e)
            }
        }

        override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
            throw CertificateException("the app takes no client certificates")
        }

        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }
}
