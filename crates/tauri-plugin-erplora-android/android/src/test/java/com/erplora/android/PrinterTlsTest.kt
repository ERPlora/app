package com.erplora.android

import java.io.ByteArrayInputStream
import java.security.cert.CertificateException
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate
import kotlin.test.Test
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * The HTTPS of a printer's own page: the printer presents a certificate it signed itself, which no
 * authority vouches for. Only that is accepted, and only on the connection to the printer.
 */
class PrinterTlsTest {

    private val selfSigned = """
            -----BEGIN CERTIFICATE-----
            MIIBXjCCAQSgAwIBAgIURVrK26O4IztgKAjzGC9SNSGpec4wCgYIKoZIzj0EAwIw
            FDESMBAGA1UEAwwJVE0tbTMwSUlJMCAXDTI2MTIxMzA5NDg0M1oYDzIxMjYxMTE5
            MDk0ODQzWjAUMRIwEAYDVQQDDAlUTS1tMzBJSUkwWTATBgcqhkjOPQIBBggqhkjO
            PQMBBwNCAARvX+DTQCBS2RYfhhcpVjQjG1+02olH3pA1vRboYONDRwV2tmiRcK88
            ILdjxKdykVeOhwPJCU+U3gNucmrnMhE6ozIwMDAdBgNVHQ4EFgQUx6KU+o0IcZsl
            8JddfS8u/N67b2QwDwYDVR0TAQH/BAUwAwEB/zAKBggqhkjOPQQDAgNIADBFAiEA
            82FUGLuCez/CwE8AWEEC0dJUxSR1XaPVq345+GmT4U4CIEZtHd2VzLGFqdW1RDRC
            gE9aKr1LkpsxS4aAdOp3C98x
            -----END CERTIFICATE-----
    """.trimIndent()

    private val signedByAnAuthority = """
            -----BEGIN CERTIFICATE-----
            MIIBeTCCAR+gAwIBAgIUHsC+aiRzbBH5sM2MyIUs7ifkPeUwCgYIKoZIzj0EAwIw
            GTEXMBUGA1UEAwwOU29tZSBBdXRob3JpdHkwIBcNMjYxMjEzMDk0ODQzWhgPMjEy
            NjExMTkwOTQ4NDNaMBoxGDAWBgNVBAMMD3ByaW50ZXIuZXhhbXBsZTBZMBMGByqG
            SM49AgEGCCqGSM49AwEHA0IABMkBqVWmJgOx4RD6nWKYvAoYE/cinO3qbc+aRhpS
            Czi1/yQdEyaFJXXS8oLfJ0YhlsT36xzmQviloqHVEmZdIfyjQjBAMB0GA1UdDgQW
            BBQrJKWG9mMaP3UHeUNayFFQDHmauTAfBgNVHSMEGDAWgBSN96tTPSIPtOJGiU4T
            twauGdAn2jAKBggqhkjOPQQDAgNIADBFAiAjV084UK+FN5jcL7qPXbWJCArvcVPX
            NbmjXb5KLvgeiAIhAIF70VIwfuR7sFSyxscpjk/bDPg+eXnSHgMdvqSNARHr
            -----END CERTIFICATE-----
    """.trimIndent()

    private val authority = """
            -----BEGIN CERTIFICATE-----
            MIIBaTCCAQ6gAwIBAgIUBasl92FFoD/XE1jvRbmPQqbdyxkwCgYIKoZIzj0EAwIw
            GTEXMBUGA1UEAwwOU29tZSBBdXRob3JpdHkwIBcNMjYxMjEzMDk0ODQzWhgPMjEy
            NjExMTkwOTQ4NDNaMBkxFzAVBgNVBAMMDlNvbWUgQXV0aG9yaXR5MFkwEwYHKoZI
            zj0CAQYIKoZIzj0DAQcDQgAEyKC8CcdKIZDKNagXlukp8y5h8pDp3pO7TNRSRLdw
            TaKQwbxtXgj7k6efAK8oFPX6KqCZHF13wNquwjd2lNR1bKMyMDAwHQYDVR0OBBYE
            FI33q1M9Ig+04kaJThO3Bq4Z0CfaMA8GA1UdEwEB/wQFMAMBAf8wCgYIKoZIzj0E
            AwIDSQAwRgIhAPzhlTdciGcUS41+fzf4nj4Rsk127gqPoHTG6oU9eFLbAiEAwu9B
            nOx58M2AzzGGGBgS6+7ktI5T9sYHMe/hQy87yW0=
            -----END CERTIFICATE-----
    """.trimIndent()

    private val namedLikeItsIssuer = """
            -----BEGIN CERTIFICATE-----
            MIIBbjCCARSgAwIBAgIUFCLIL71bPFIWHeMEJosrY5y/TjgwCgYIKoZIzj0EAwIw
            FDESMBAGA1UEAwwJVE0tbTMwSUlJMCAXDTI2MTIxMzA5NDg1NloYDzIxMjYxMTE5
            MDk0ODU2WjAUMRIwEAYDVQQDDAlUTS1tMzBJSUkwWTATBgcqhkjOPQIBBggqhkjO
            PQMBBwNCAAQLR31O6P+WLTsEUPZSKy+AA1MQaXK1pCrhsgqCKHXDYHQvjnbOfoo+
            O1XtUToZF3g4y+3gLMmwpUjWOqN5Mn9Bo0IwQDAdBgNVHQ4EFgQUcYb9cPF/kHmM
            ObziF4iRDGARrYcwHwYDVR0jBBgwFoAUqiJlv8FeSWKeJ6kZWtWX7NaR5OUwCgYI
            KoZIzj0EAwIDSAAwRQIhAIz3fDpT9ddmxWLiG0GaFbFJzbwWCC4Et+8zf597D/ih
            AiAL8KmEbvOjN2O3I2HS5pKKDFWekJXaBCirCJfuDHZsaA==
            -----END CERTIFICATE-----
    """.trimIndent()

    private fun certificate(pem: String): X509Certificate =
        CertificateFactory.getInstance("X.509").generateCertificate(ByteArrayInputStream(pem.toByteArray())) as X509Certificate

    @Test
    fun `a lone certificate the printer signed itself is accepted`() {
        PrinterTls.SelfSignedOnly.checkServerTrusted(arrayOf(certificate(selfSigned)), "ECDHE_ECDSA")
    }

    @Test
    fun `a certificate an authority signed is not the printer's own`() {
        assertFailsWith<CertificateException> {
            PrinterTls.SelfSignedOnly.checkServerTrusted(arrayOf(certificate(signedByAnAuthority)), "ECDHE_ECDSA")
        }
        assertFailsWith<CertificateException> {
            val chain = arrayOf(certificate(signedByAnAuthority), certificate(authority))
            PrinterTls.SelfSignedOnly.checkServerTrusted(chain, "ECDHE_ECDSA")
        }
    }

    @Test
    fun `a certificate named like its issuer but signed by another key is not accepted`() {
        assertFailsWith<CertificateException> {
            PrinterTls.SelfSignedOnly.checkServerTrusted(arrayOf(certificate(namedLikeItsIssuer)), "ECDHE_ECDSA")
        }
    }

    @Test
    fun `no certificate at all is not accepted`() {
        assertFailsWith<CertificateException> { PrinterTls.SelfSignedOnly.checkServerTrusted(emptyArray(), "ECDHE_ECDSA") }
        assertFailsWith<CertificateException> { PrinterTls.SelfSignedOnly.checkServerTrusted(null, "ECDHE_ECDSA") }
    }

    @Test
    fun `the app never presents itself to a printer with a certificate`() {
        assertFailsWith<CertificateException> {
            PrinterTls.SelfSignedOnly.checkClientTrusted(arrayOf(certificate(selfSigned)), "ECDHE_ECDSA")
        }
    }

    @Test
    fun `the page is only taken from the address the app connected to`() {
        val verifier = PrinterTls.hostnameVerifier("172.16.10.1")

        assertTrue(verifier.verify("172.16.10.1", null))
        assertFalse(verifier.verify("192.168.1.10", null))
    }
}
