package com.misterdownloadmanager.android

import java.util.Locale

/**
 * The metadata another app may supply with the text or address it shares to MDM, and the
 * shared text itself when the usual extra is blank: rules for keeping what was legitimately
 * given and nothing more.
 *
 * Pure JVM (no Android types), so its rules are unit-tested alongside [ShareLink]. A title is
 * only ever a fallback for the dialog (shown when the page states no title of its own), never
 * an override, and a MIME type is only ever kept as reported, never invented: absent or
 * implausible values stay null. The app's side repeats the same cleaning
 * (crates/app/src/android.rs), so neither side trusts the other's input alone.
 */
object ShareMeta {
    /** How long a shared title may be, in Unicode code points (never split mid-surrogate). */
    const val MAX_TITLE_CHARS = 200

    /** How long a shared MIME type may be; longer is not a plausible `type/subtype`. */
    const val MAX_MIME_CHARS = 100

    // A MIME type: token "/" token, ASCII only (RFC 2045 token characters, minus the
    // separators that would end the type). Parameters ("; charset=…") are not part of it.
    private val MIME = Regex("^[A-Za-z0-9!#$&^_.+-]+/[A-Za-z0-9!#$&^_.+-]+$")

    /**
     * The shared text to use: [primary] (the intent's text extra, or for ACTION_VIEW its data)
     * when it is not blank, else the clipboard data's item text, else its item's URI string,
     * else null. Blank candidates are passed over, never used as empty text.
     */
    fun resolveText(primary: String?, clipText: String?, clipUri: String?): String? {
        for (candidate in listOf(primary, clipText, clipUri)) {
            val text = candidate?.trim().orEmpty()
            if (text.isNotEmpty()) return text
        }
        return null
    }

    /**
     * The title another app supplied with a share: [subject] (EXTRA_SUBJECT) when it cleans to
     * something, else [title] (EXTRA_TITLE), else null. Nothing is made up when both are
     * absent or blank.
     */
    fun preferredTitle(subject: CharSequence?, title: CharSequence?): String? =
        cleanTitle(subject) ?: cleanTitle(title)

    /**
     * [value] as a title the dialog may show: control characters and Unicode bidi controls
     * (U+061C, U+200E, U+200F, U+202A..U+202E, U+2066..U+2069 — they can reorder how the text
     * around them reads, so a title must not carry them) removed, runs of whitespace collapsed
     * to one space, trimmed, and capped at [MAX_TITLE_CHARS] code points without splitting a
     * surrogate pair. Blank (or only such characters) is null.
     */
    fun cleanTitle(value: CharSequence?): String? {
        val s = value?.toString() ?: return null
        val out = StringBuilder()
        var pendingSpace = false
        var i = 0
        while (i < s.length) {
            val cp = s.codePointAt(i)
            i += Character.charCount(cp)
            if (isBidiControl(cp)) continue
            if (Character.isWhitespace(cp) || Character.isSpaceChar(cp)) {
                pendingSpace = true
                continue
            }
            if (Character.isISOControl(cp)) continue
            if (pendingSpace && out.isNotEmpty()) out.append(' ')
            pendingSpace = false
            out.appendCodePoint(cp)
        }
        var result = out.toString().trim()
        if (result.codePointCount(0, result.length) > MAX_TITLE_CHARS) {
            val end = result.offsetByCodePoints(0, MAX_TITLE_CHARS)
            result = result.substring(0, end).trimEnd()
        }
        return result.ifEmpty { null }
    }

    /**
     * [value] as a MIME type: itself, in lower case, when it is a plausible `type/subtype`
     * token pair of at most [MAX_MIME_CHARS] characters, else null. Never a default: a missing
     * or implausible type stays missing, and wildcards (`*`/`*`) are not a type another app
     * supplied for a link.
     */
    fun mime(value: String?): String? {
        val v = value?.trim().orEmpty()
        if (v.isEmpty() || v.length > MAX_MIME_CHARS) return null
        if (!MIME.matches(v)) return null
        return v.lowercase(Locale.ROOT)
    }

    /** Whether [cp] is a Unicode bidi control character (see [cleanTitle]). */
    private fun isBidiControl(cp: Int): Boolean =
        cp == 0x061C || cp == 0x200E || cp == 0x200F ||
            cp in 0x202A..0x202E || cp in 0x2066..0x2069
}
