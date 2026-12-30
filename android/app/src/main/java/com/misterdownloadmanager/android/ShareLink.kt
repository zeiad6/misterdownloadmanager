package com.misterdownloadmanager.android

/**
 * What another app shared with MDM, read from its intent before the sheet opens: the links in
 * it, the web page MDM's browser can open, and the host shown beside that action.
 *
 * Pure JVM (no Android types), so its rules are unit-tested. Links are found as the app's own
 * `links_in` finds them (crates/app/src/android.rs), so the sheet offers exactly what Add link
 * takes; only an http or https address with a host may go to the browser, never `file:`,
 * `content:`, `javascript:` or another scheme.
 */
object ShareLink {
    /** What a shared text or a tapped address holds. */
    data class Shared(val text: String, val links: List<String>, val web: String?) {
        /** Whether MDM's Add link can take a link from it. */
        val canDownload: Boolean get() = links.isNotEmpty()

        /** Whether MDM's browser can open a web address from it. */
        val canBrowse: Boolean get() = web != null
    }

    private val SCHEMES = listOf("http://", "https://", "ftp://", "magnet:?")
    // Whitespace as Rust's `split_whitespace` reads it: Unicode spaces too (a no-break space in a shared line).
    private val SPACE = Regex("[\\s\\p{Z}]+")

    /**
     * [text] shared to MDM (ACTION_SEND's text), or null when it is blank. When [text] is
     * blank, the clipboard fallback ([ShareMeta.resolveText]'s [clipText], then [clipUri]) is
     * the shared text instead, so a share that carried its text only as clipboard data is
     * still offered.
     */
    fun shared(text: String?, clipText: String? = null, clipUri: String? = null): Shared? =
        analyze(ShareMeta.resolveText(text, clipText, clipUri))

    /**
     * [data] of an address opened with MDM (ACTION_VIEW), or null when it is blank, with the
     * same clipboard fallback as [shared] when [data] is blank.
     */
    fun opened(data: String?, clipText: String? = null, clipUri: String? = null): Shared? =
        analyze(ShareMeta.resolveText(data, clipText, clipUri))

    private fun analyze(raw: String?): Shared? {
        val text = raw?.trim().orEmpty()
        if (text.isEmpty()) return null
        val links = linksIn(text)
        val web = links.firstNotNullOfOrNull { webAddress(it) } ?: webAddress(text)
        return Shared(text, links, web)
    }

    /**
     * The links in [text], in the order written: the same four schemes and trimming as the
     * app's `links_in` (crates/app/src/android.rs), so the sheet offers exactly what Add link
     * will take.
     */
    fun linksIn(text: String): List<String> {
        val out = ArrayList<String>()
        for (raw in text.split(SPACE)) {
            val word = raw.trimStart { it == '(' || it == '<' || it == '"' || it == '\'' }
            val lower = word.lowercase()
            if (SCHEMES.none { lower.startsWith(it) }) continue
            val link = word.trimEnd { it in ".,;:!?)>\"'" }
            // Rust's `links_in` counts UTF-8 bytes, not characters: a link with an accent is longer.
            if (link.toByteArray(Charsets.UTF_8).size > 9 && link !in out) out.add(link)
        }
        return out
    }

    /**
     * [value] as an address the browser may load: http or https with a host, its scheme written
     * in lower case (the rest as given), or null. Other schemes, spaces and control characters
     * are refused.
     */
    fun webAddress(value: String?): String? {
        val s = value?.trim() ?: return null
        if (s.isEmpty() || s.any { it.isWhitespace() || Character.isSpaceChar(it) || it.code < 0x20 || it.code == 0x7f }) return null
        val lower = s.lowercase()
        val scheme = when {
            lower.startsWith("https://") -> "https://"
            lower.startsWith("http://") -> "http://"
            else -> return null
        }
        val rest = s.substring(scheme.length)
        val authority = rest.takeWhile { it != '/' && it != '?' && it != '#' }
        val hostPort = authority.substringAfterLast('@')
        if (hostPort.isEmpty()) return null
        val host = if (hostPort.startsWith("[")) {
            val close = hostPort.indexOf(']')
            if (close <= 1) return null
            hostPort.substring(1, close)
        } else {
            hostPort.substringBefore(':')
        }
        if (host.isEmpty() || host.all { it == '.' }) return null
        return scheme + rest
    }

    /** [url]'s host, as the sheet names the site beside the browser action, or null. */
    fun host(url: String?): String? {
        val s = webAddress(url) ?: return null
        val rest = s.substringAfter("://")
        val authority = rest.takeWhile { it != '/' && it != '?' && it != '#' }
        val hostPort = authority.substringAfterLast('@')
        val host = if (hostPort.startsWith("[")) {
            hostPort.substringBefore(']').removePrefix("[")
        } else {
            hostPort.substringBefore(':')
        }
        return host.lowercase().ifEmpty { null }
    }
}
