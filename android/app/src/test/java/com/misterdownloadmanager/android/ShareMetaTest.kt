package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What another app supplies with a share: the title and MIME type kept, and the text fallback. */
class ShareMetaTest {
    @Test
    fun `a shared title is cleaned and capped, never invented`() {
        // Bidi controls and other control characters go; whitespace runs collapse to one space.
        assertEquals(
            "Safe title here now",
            ShareMeta.cleanTitle("Safe\u202E title\u200F\u0007  here\u2066 now\u2069"),
        )
        assertEquals("a b c", ShareMeta.cleanTitle("  a \n\t  b\u00A0 c  "))
        assertEquals("x", ShareMeta.cleanTitle("\u0000\u202Ax"))
        for (blank in listOf(null, "", "   ", "\u202E\u200F", "\u0000\u0007")) {
            assertNull("blank stays nothing: $blank", ShareMeta.cleanTitle(blank))
        }

        // Capped at 200 code points, never splitting a surrogate pair: 199 letters and an
        // emoji make 200 code points (201 UTF-16 chars), the rest is cut.
        val capped = ShareMeta.cleanTitle("a".repeat(199) + "\uD83D\uDE00" + "b".repeat(50))!!
        assertEquals(200, capped.codePointCount(0, capped.length))
        assertTrue(capped.endsWith("\uD83D\uDE00"))
        val emojis = ShareMeta.cleanTitle("\uD83D\uDE00".repeat(250))!!
        assertEquals(200, emojis.codePointCount(0, emojis.length))
    }

    @Test
    fun `the subject is preferred, the title is the fallback`() {
        assertEquals("Subject", ShareMeta.preferredTitle(" Subject ", "Title"))
        assertEquals("Title", ShareMeta.preferredTitle("  ", "Title"))
        assertEquals("Title", ShareMeta.preferredTitle("\u202E", "Title"))
        assertEquals("Title", ShareMeta.preferredTitle(null, "Title"))
        assertNull(ShareMeta.preferredTitle(null, null))
        assertNull(ShareMeta.preferredTitle(" ", " "))
    }

    @Test
    fun `only a plausible MIME type is kept, in lower case`() {
        assertEquals("text/plain", ShareMeta.mime("TEXT/Plain"))
        assertEquals("application/pdf", ShareMeta.mime("Application/PDF"))
        assertEquals("application/vnd.example+zip", ShareMeta.mime("application/vnd.example+zip"))
        assertEquals("text/plain", ShareMeta.mime("  text/plain  "))
        for (bad in listOf(
            null, "", "  ", "text", "text/", "/plain", "text/plain/extra",
            "text/plain;charset=utf-8", "*/*", "text/pl@in", "text /plain",
        )) {
            assertNull("refused: $bad", ShareMeta.mime(bad))
        }
        assertNull(ShareMeta.mime("a".repeat(60) + "/" + "b".repeat(60)))
    }

    @Test
    fun `a blank text falls back to the clipboard's text, then its URI`() {
        assertEquals(
            "https://example.com/a.zip",
            ShareMeta.resolveText(" https://example.com/a.zip ", "magnet:?xt=urn:btih:abc", null),
        )
        assertEquals(
            "magnet:?xt=urn:btih:abc",
            ShareMeta.resolveText("  ", "magnet:?xt=urn:btih:abc", "content://x/1"),
        )
        assertEquals("content://x/1", ShareMeta.resolveText(null, " ", "content://x/1"))
        assertNull(ShareMeta.resolveText("", null, "  "))
    }
}
