package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What another app shares with MDM: the links found, the web address opened, the host named. */
class ShareLinkTest {
    @Test
    fun `links in text are found as the app finds them`() {
        assertEquals(
            listOf("https://example.com/a.zip", "http://x.org/b.iso"),
            ShareLink.linksIn("Look at this: https://example.com/a.zip, and (http://x.org/b.iso)."),
        )
        assertEquals(
            listOf("magnet:?xt=urn:btih:abc&dn=x", "ftp://h/f.bin", "https://example.com/a.zip"),
            ShareLink.linksIn("magnet:?xt=urn:btih:abc&dn=x\nftp://h/f.bin https://example.com/a.zip"),
        )
        assertTrue(ShareLink.linksIn("no links here, just www.example.com").isEmpty())
        assertEquals(
            listOf("https://example.com/a.zip", "ftp://h/f.bin"),
            ShareLink.linksIn("https://example.com/a.zip\u00a0ftp://h/f.bin"),
        )
        assertEquals(
            listOf("HTTPS://Example.com/x", "https://Example.com/x"),
            ShareLink.linksIn("HTTPS://Example.com/x https://Example.com/x"),
        )
    }

    @Test
    fun `only an http or https address with a host may go to the browser`() {
        assertEquals("https://example.com/a?b=1", ShareLink.webAddress("https://example.com/a?b=1"))
        assertEquals("http://Example.com/x", ShareLink.webAddress("HTTP://Example.com/x"))
        assertEquals("https://user:pw@host:8443/x", ShareLink.webAddress("https://user:pw@host:8443/x"))
        assertEquals("https://[2001:db8::1]:8443/x", ShareLink.webAddress("https://[2001:db8::1]:8443/x"))
        for (bad in listOf(
            null, "", "   ", "file:///etc/passwd", "content://com.example/x", "javascript:alert(1)",
            "data:text/html,hi", "ftp://host/file", "magnet:?xt=urn:btih:abc",
            "https://", "http:///path", "http://?q", "https://@", "https://.",
            "https://exa mple.com", "https://example.com/x\ny", "javascript:https://example.com",
        )) {
            assertNull("refused: $bad", ShareLink.webAddress(bad))
        }
    }

    @Test
    fun `shared text offers its first web link and every downloadable link`() {
        val both = ShareLink.shared("See https://example.com/page and magnet:?xt=urn:btih:abc")!!
        assertTrue(both.canDownload)
        assertTrue(both.canBrowse)
        assertEquals("https://example.com/page", both.web)
        assertEquals(listOf("https://example.com/page", "magnet:?xt=urn:btih:abc"), both.links)

        val ftp = ShareLink.shared("ftp://host/file.bin")!!
        assertTrue(ftp.canDownload)
        assertFalse(ftp.canBrowse)
        assertNull(ftp.web)

        val none = ShareLink.shared("just words")!!
        assertFalse(none.canDownload)
        assertFalse(none.canBrowse)
        assertNull(ShareLink.shared("   "))
    }

    @Test
    fun `a tapped address is checked before it reaches the browser`() {
        val web = ShareLink.opened("https://example.com/a")!!
        assertTrue(web.canBrowse)
        assertTrue(web.canDownload)
        assertEquals("https://example.com/a", web.web)

        val blocked = ShareLink.opened("file:///sdcard/secret.txt")!!
        assertFalse(blocked.canBrowse)
        assertFalse(blocked.canDownload)
        assertNull(ShareLink.opened("  "))
    }

    @Test
    fun `the browser action names the site`() {
        assertEquals("example.com", ShareLink.host("https://user@Example.com:8443/x"))
        assertEquals("2001:db8::1", ShareLink.host("https://[2001:db8::1]:8443/x"))
        assertEquals("example.com", ShareLink.host("https://example.com"))
        assertNull(ShareLink.host("file:///x"))
        assertNull(ShareLink.host(null))
    }
}
