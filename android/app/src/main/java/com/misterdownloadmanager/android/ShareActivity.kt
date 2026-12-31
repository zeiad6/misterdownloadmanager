package com.misterdownloadmanager.android

import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Bundle
import android.text.TextUtils
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

/**
 * A link shared to MDM from another app: the sheet asks first whether to add it to MDM's
 * downloads or open it in MDM's browser, and only the chosen action starts the app.
 *
 * The activity is exported (the manifest's Share and typed link filters) and does not run the
 * app itself: both actions hand an explicit intent to [MainActivity], which starts the app or
 * passes the link to the one already running. What travels on is only the resolved shared text
 * (the text extra, or a clipboard-data text/URI fallback when that is blank) or the validated
 * web address — and, for Add to Downloads only, the subject/title and MIME type the sharing
 * app legitimately supplied with it, passed on as metadata to the dialog (the title is its
 * fallback title; see [ShareMeta]). No stream and no other extra travels on.
 */
class ShareActivity : AppCompatActivity() {
    private lateinit var k: Tokens
    private var closing = false

    private fun tr(s: String) = Browser.tr(s)

    override fun onCreate(savedInstanceState: Bundle?) {
        // MDM's Look and words for the sheet, before the screen is made, when the native
        // library can be read without the app running; English and the phone's theme otherwise.
        words()
        super.onCreate(savedInstanceState)
        val action = intent?.action
        if (action != Intent.ACTION_SEND && action != Intent.ACTION_VIEW) {
            finish()
            return
        }
        val (clipText, clipUri) = clipFallback()
        val shared = if (action == Intent.ACTION_SEND) {
            ShareLink.shared(
                intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString(),
                clipText,
                clipUri,
            )
        } else {
            ShareLink.opened(intent.dataString, clipText, clipUri)
        }
        // What the sharing app supplied with it, for Add to Downloads (cleaned on the app's
        // side too): its subject/title as given and its validated MIME type. Nothing is
        // invented when they are absent.
        val subject = intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT)?.toString()
        val title = intent.getCharSequenceExtra(Intent.EXTRA_TITLE)?.toString()
        val mime = ShareMeta.mime(intent.type)
        k = Tokens(this)
        setUpWindow()
        build(shared, subject, title, mime)
    }

    /** The sheet's words and MDM's Look, when the native library can be read before the app runs. */
    private fun words() {
        Browser.init(applicationContext)
        try {
            System.loadLibrary("mdm")
        } catch (t: Throwable) {
            // The sheet still shows, in English (Browser.tr's fallback), as the phone is.
            Log.w(Browser.TAG, "the native library for the share sheet's words", t)
            return
        }
        try {
            Browser.loadTexts()
            delegate.localNightMode = Browser.nightMode
        } catch (t: Throwable) {
            Log.w(Browser.TAG, "the browser's words", t)
        }
    }

    private fun setUpWindow() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        window.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        @Suppress("DEPRECATION")
        window.statusBarColor = Color.TRANSPARENT
        @Suppress("DEPRECATION")
        window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        window.setDimAmount(0.32f)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            isAppearanceLightStatusBars = !k.dark
            isAppearanceLightNavigationBars = !k.dark
        }
    }

    private fun build(shared: ShareLink.Shared?, subject: String?, title: String?, mime: String?) {
        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.TRANSPARENT)
            layoutDirection = if (Browser.rtl) View.LAYOUT_DIRECTION_RTL else View.LAYOUT_DIRECTION_LTR
            setOnClickListener { dismiss() }
        }
        val sheet = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutDirection = root.layoutDirection
            background = GradientDrawable().apply {
                setColor(k.sheet)
                val r = k.dp(28).toFloat()
                cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
            }
            // Only the dimmed space around the sheet dismisses it.
            isClickable = true
            setPadding(0, k.dp(8), 0, k.dp(16))
        }
        root.addView(sheet, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM,
        ))
        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
            sheet.setPadding(bars.left, k.dp(8), bars.right, k.dp(16) + bars.bottom)
            insets
        }

        sheet.addView(View(this).apply { background = k.round(k.handle, 2f) }, LinearLayout.LayoutParams(k.dp(32), k.dp(4)).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            setMargins(0, k.dp(14), 0, k.dp(14))
        })
        val heading = k.label(tr("Share to MDM"), 22f).apply { setPaddingRelative(k.dp(24), 0, k.dp(24), k.dp(12)) }
        ViewCompat.setAccessibilityHeading(heading, true)
        sheet.addView(heading, k.matchWrap())

        shared?.let { s ->
            val preview = k.label(summarize(s.text), 14f, k.muted).apply {
                maxLines = 3
                ellipsize = TextUtils.TruncateAt.END
                background = k.round(k.grid, 14f)
                setPadding(k.dp(14), k.dp(10), k.dp(14), k.dp(10))
            }
            sheet.addView(preview, LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            ).apply {
                setMarginStart(k.dp(24))
                setMarginEnd(k.dp(24))
                bottomMargin = k.dp(8)
            })
        }

        val canDownload = shared?.canDownload == true
        val canBrowse = shared?.canBrowse == true
        if (!canDownload && !canBrowse) {
            sheet.addView(k.label(tr("No link to download or open in this text."), 14f, k.muted).apply {
                setPaddingRelative(k.dp(24), k.dp(4), k.dp(24), k.dp(8))
            }, k.matchWrap())
        }

        val text = shared?.text
        val download = k.row(
            Glyph.Kind.DOWNLOAD,
            tr("Add to Downloads"),
            null,
            null,
            if (canDownload && text != null) ({ addToDownloads(text, subject, title, mime) }) else null,
        )
        if (!canDownload) grey(download)
        sheet.addView(download, k.matchWrap())

        val web = shared?.web
        val browser = k.row(
            Glyph.Kind.GLOBE,
            tr("Open in MDM Browser"),
            ShareLink.host(web),
            null,
            if (canBrowse && web != null) ({ openInBrowser(web) }) else null,
        )
        if (!canBrowse) grey(browser)
        sheet.addView(browser, k.matchWrap())

        val buttons = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.END
            setPaddingRelative(k.dp(24), k.dp(8), k.dp(24), 0)
        }
        buttons.addView(cancelButton())
        sheet.addView(buttons, k.matchWrap())

        setContentView(root)
    }

    /** A disabled action: dimmed, unclickable, still read by TalkBack beside the message. */
    private fun grey(view: View) {
        view.alpha = 0.38f
        view.isEnabled = false
    }

    private fun summarize(text: String): String {
        val flat = text.replace(Regex("\\s+"), " ").trim()
        if (flat.length <= PREVIEW_CHARS) return flat
        var cut = PREVIEW_CHARS
        if (Character.isHighSurrogate(flat[cut - 1])) cut -= 1
        return flat.substring(0, cut).trimEnd() + "…"
    }

    private fun cancelButton(): TextView = TextView(this).apply {
        text = tr("Cancel")
        setTextColor(k.text)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        setTypeface(typeface, Typeface.BOLD)
        gravity = Gravity.CENTER
        minHeight = k.dp(48)
        minWidth = k.dp(48)
        setPaddingRelative(k.dp(24), k.dp(12), k.dp(24), k.dp(12))
        background = k.ripple(k.round(k.grid, 24f), k.round(-1, 24f))
        setOnClickListener { dismiss() }
    }

    /**
     * The incoming intent's first clipboard item's text and URI string, for the fallback when
     * the text extra (or the VIEW data) is blank. [ShareLink] decides which of them is used;
     * only the resolved text travels on, never the clip data itself.
     */
    private fun clipFallback(): Pair<String?, String?> {
        val item = intent.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)
            ?: return null to null
        return item.text?.toString() to item.uri?.toString()
    }

    /**
     * MDM's Add link for the shared text: the app's own Share handling (MainActivity.links),
     * which opens the Download File Info for confirmation — nothing downloads on its own. The
     * sharing app's subject/title travel on only when it actually supplied them (blank ones
     * are dropped), and its MIME type only when it validated ([ShareMeta.mime]); no type is
     * set when it did not, so nothing is defaulted. No stream or other extra is forwarded.
     */
    private fun addToDownloads(text: String, subject: String?, title: String?, mime: String?) {
        val i = Intent(this, MainActivity::class.java)
            .setAction(Intent.ACTION_SEND)
            .putExtra(Intent.EXTRA_TEXT, text)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (mime != null) i.setType(mime)
        if (!subject.isNullOrBlank()) i.putExtra(Intent.EXTRA_SUBJECT, subject)
        if (!title.isNullOrBlank()) i.putExtra(Intent.EXTRA_TITLE, title)
        launch(i)
    }

    /** MDM's browser for the shared web address (MainActivity opens BrowserActivity itself). */
    private fun openInBrowser(url: String) {
        val i = Intent(this, MainActivity::class.java)
            .putExtra(Browser.EXTRA_OPEN, true)
            .putExtra(Browser.EXTRA_URL, url)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        launch(i)
    }

    private fun launch(i: Intent) {
        try {
            startActivity(i)
        } catch (e: ActivityNotFoundException) {
            Log.w(Browser.TAG, "the app's own screen", e)
        }
        dismiss()
    }

    private fun dismiss() {
        if (closing) return
        closing = true
        finish()
    }

    private companion object {
        /** How much of the shared text the sheet shows before it ends with an ellipsis. */
        const val PREVIEW_CHARS = 160
    }
}
