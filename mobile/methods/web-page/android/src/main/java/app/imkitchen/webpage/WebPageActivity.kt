package app.imkitchen.webpage

import android.annotation.SuppressLint
import android.app.Activity
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import kotlin.concurrent.thread
import org.json.JSONTokener

/**
 * Shows a page of the web to the person for `WebPage.open`, under a bar that
 * says whose page it is and holds the two ways out: leaving, and taking the
 * page as it is shown. The page is fetched by this device, as a browser of
 * the person does: what its site asks of one (a consent, a check that a
 * person is there) is theirs to pass, here. A page asked for without a
 * `doneLabel` is one to read: leaving is the only way out.
 */
class WebPageActivity : Activity() {

    private lateinit var web: WebView
    private lateinit var host: TextView
    private lateinit var done: TextView
    private lateinit var loading: ProgressBar
    private var taking = false

    override fun onCreate(savedInstanceState: Bundle?) {
        val colors = Colors.of(resources.configuration)
        // The web view tells a page which theme the person prefers by the
        // one of its activity: the light one unless the system is dark.
        setTheme(
            if (colors.dark) android.R.style.Theme_DeviceDefault_NoActionBar
            else android.R.style.Theme_DeviceDefault_Light_NoActionBar
        )
        super.onCreate(savedInstanceState)
        // Recreated in a process that no longer knows who asked.
        val question = WebPages.peek() ?: return finish()
        paintSystemBars(colors)
        setContentView(layout(question, colors))
        web.loadUrl(question.url)
    }

    // The colours of `--color-*` in src/styles/tokens.css, light and dark.
    private class Colors(
        val dark: Boolean,
        val paper: Int,
        val line: Int,
        val ink: Int,
        val inkMuted: Int,
        val accent: Int,
        val onAccent: Int
    ) {
        companion object {
            fun of(configuration: Configuration): Colors {
                val night = configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK ==
                    Configuration.UI_MODE_NIGHT_YES
                return if (night) {
                    Colors(true, c("#1b140c"), c("#3a2e21"), c("#fbf5e9"), c("#b5a894"), c("#f58a47"), c("#1b140c"))
                } else {
                    Colors(false, c("#fbf5e9"), c("#e8dfc8"), c("#1b140c"), c("#6f6354"), c("#b03d14"), c("#ffffff"))
                }
            }

            private fun c(hex: String) = Color.parseColor(hex)
        }
    }

    @Suppress("DEPRECATION")
    private fun paintSystemBars(colors: Colors) {
        window.statusBarColor = colors.paper
        window.navigationBarColor = colors.paper
        if (colors.dark) return
        var flags = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            flags = flags or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
        }
        window.decorView.systemUiVisibility = flags
    }

    private fun dp(value: Int): Int =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value.toFloat(), resources.displayMetrics).toInt()

    private fun layout(question: WebPages.Question, colors: Colors): View {
        val cancel = TextView(this).apply {
            text = question.cancelLabel
            setTextColor(colors.ink)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
            gravity = Gravity.CENTER
            setPadding(dp(16), 0, dp(16), 0)
            setOnClickListener { leave() }
        }
        host = TextView(this).apply {
            text = Uri.parse(question.url).host
            setTextColor(colors.inkMuted)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            gravity = Gravity.CENTER
            maxLines = 1
            // Whose page this is shows at the end of a long name.
            ellipsize = TextUtils.TruncateAt.START
        }
        done = TextView(this).apply {
            text = question.doneLabel
            setTextColor(colors.onAccent)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            setPadding(dp(16), 0, dp(16), 0)
            background = GradientDrawable().apply {
                cornerRadius = dp(18).toFloat()
                setColor(colors.accent)
            }
            // Nothing to take until a page is shown.
            isEnabled = false
            alpha = DISABLED
            setOnClickListener { take() }
            // A page to read: nothing is taken.
            if (question.doneLabel.isBlank()) visibility = View.GONE
        }
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, 0, dp(12), 0)
            addView(cancel, LinearLayout.LayoutParams(WRAP_CONTENT, MATCH_PARENT))
            addView(host, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(done, LinearLayout.LayoutParams(WRAP_CONTENT, dp(36)).apply { leftMargin = dp(12) })
        }
        loading = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progressTintList = ColorStateList.valueOf(colors.accent)
            progressBackgroundTintList = ColorStateList.valueOf(colors.line)
        }
        web = page()
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(colors.paper)
            addView(bar, LinearLayout.LayoutParams(MATCH_PARENT, dp(56)))
            question.hint?.takeIf { it.isNotBlank() }?.let { said ->
                val hint = TextView(this@WebPageActivity).apply {
                    text = said
                    setTextColor(colors.inkMuted)
                    setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
                    setPadding(dp(16), 0, dp(16), dp(10))
                }
                addView(hint, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            }
            addView(loading, LinearLayout.LayoutParams(MATCH_PARENT, dp(3)))
            addView(web, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
    }

    // A site checks that a person is there with a script: without scripts,
    // the page behind the check is never shown.
    @SuppressLint("SetJavaScriptEnabled")
    private fun page(): WebView = WebView(this).apply {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        // The check often runs in a frame of another site, which keeps what
        // it found in a cookie of its own.
        CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
        webViewClient = object : WebViewClient() {
            // Pages only: a link that opens another app goes nowhere.
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
                request.url.scheme?.lowercase() !in SCHEMES

            override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
                shownAt(url)
            }

            override fun onPageFinished(view: WebView, url: String?) {
                shownAt(url)
                if (!taking) {
                    done.isEnabled = true
                    done.alpha = 1f
                }
            }

            // The page took its renderer down with it: the app stays up.
            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                answer(WebPages.Answer.Failed("the page could not be shown"))
                return true
            }
        }
        webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, newProgress: Int) {
                loading.progress = newProgress
                loading.visibility = if (newProgress >= 100) View.INVISIBLE else View.VISIBLE
            }
        }
    }

    private fun shownAt(url: String?) {
        url?.let { Uri.parse(it).host }?.let { host.text = it }
    }

    /** Hands over the page as it is shown now. */
    private fun take() {
        val question = WebPages.peek() ?: return finish()
        if (taking) return
        taking = true
        done.isEnabled = false
        done.alpha = DISABLED
        val url = web.url ?: question.url
        // A page too heavy to be handed over does not cross to this side.
        val script = "(function(){var e=document.documentElement;if(!e)return '';" +
            "var h=e.outerHTML;return h.length>${question.maxBytes}?null:h})()"
        web.evaluateJavascript(script) { said ->
            thread(name = "web-page-take") {
                val answer = try {
                    read(said, url, question.maxBytes)
                } catch (e: Exception) {
                    WebPages.Answer.Failed(e.toString())
                } catch (e: OutOfMemoryError) {
                    WebPages.Answer.TooLarge
                }
                runOnUiThread { answer(answer) }
            }
        }
    }

    /** What the script answered, which comes written as JSON. */
    private fun read(said: String?, url: String, maxBytes: Int): WebPages.Answer {
        if (said == null || said == "null") return WebPages.Answer.TooLarge
        val html = JSONTokener(said).nextValue() as? String
            ?: return WebPages.Answer.Failed("the page could not be read")
        if (html.toByteArray(Charsets.UTF_8).size > maxBytes) return WebPages.Answer.TooLarge
        return WebPages.Answer.Taken(url, html)
    }

    private fun leave() = answer(WebPages.Answer.Left)

    @Deprecated("The platform API: this activity is not an androidx one.")
    override fun onBackPressed() {
        if (::web.isInitialized && web.canGoBack()) web.goBack() else leave()
    }

    private fun answer(answer: WebPages.Answer) {
        WebPages.take()?.answer?.invoke(answer)
        finish()
    }

    override fun onDestroy() {
        // Closed some other way: whoever asked is not left waiting.
        if (isFinishing) WebPages.take()?.answer?.invoke(WebPages.Answer.Left)
        if (::web.isInitialized) {
            (web.parent as? LinearLayout)?.removeView(web)
            web.destroy()
        }
        super.onDestroy()
    }

    internal companion object {
        /** What a page is fetched over. */
        val SCHEMES = setOf("http", "https")
        const val DISABLED = 0.4f
    }
}
