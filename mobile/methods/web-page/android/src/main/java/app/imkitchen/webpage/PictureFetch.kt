package app.imkitchen.webpage

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.webkit.WebViewClient
import org.json.JSONObject

/**
 * Fetches one picture for `WebPage.picture`, with a web view nobody sees:
 * the browser the person passed the checks of the site in, with the cookies
 * that say so. It holds an empty page of ours, said to be at `site` (where
 * the picture is), whose one script asks for the picture: a request of the
 * site to itself. Nothing of the site is run here.
 *
 * Made, started and ended on the main thread; answers once, there.
 */
internal class PictureFetch(
    context: Context,
    private val site: String,
    private val url: String,
    private val maxBytes: Int,
    private val answer: (Picture?) -> Unit
) {
    class Picture(val base64: String, val mimeType: String)

    private val main = Handler(Looper.getMainLooper())
    private var web: WebView? = WebView(context)
    private var asked = false

    // The script is ours, and so is the page it runs in.
    @SuppressLint("SetJavaScriptEnabled")
    fun start() {
        val web = web ?: return
        web.settings.javaScriptEnabled = true
        web.addJavascriptInterface(Port(), PORT)
        web.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView, shown: String?) {
                if (asked) return
                asked = true
                view.evaluateJavascript(script(), null)
            }
        }
        web.loadDataWithBaseURL(site, PAGE, "text/html", "utf-8", null)
        main.postDelayed({ end(null, "not answered in time") }, TIMEOUT_MS)
    }

    /**
     * Asks for the picture as a page of its site would, in the kinds the
     * api keeps, and hands it over as a `data:` address.
     */
    private fun script(): String = """
        (function () {
          var port = window.$PORT;
          fetch(${JSONObject.quote(url)}, { credentials: 'include', headers: { Accept: '$KINDS' } })
            .then(function (answer) {
              if (!answer.ok) throw new Error('answered ' + answer.status);
              return answer.blob();
            })
            .then(function (picture) {
              if (picture.size > $maxBytes) throw new Error('weighs ' + picture.size + ' bytes');
              var reader = new FileReader();
              reader.onload = function () { port.had(String(reader.result)); };
              reader.onerror = function () { port.left('could not be read'); };
              reader.readAsDataURL(picture);
            })
            .catch(function (err) { port.left(String(err)); });
        })()
    """.trimIndent()

    /** What the script answers with, from a thread of the web view. */
    private inner class Port {
        @JavascriptInterface
        fun had(address: String) {
            val picture = read(address)
            main.post { end(picture, "not a picture") }
        }

        @JavascriptInterface
        fun left(reason: String) {
            main.post { end(null, reason) }
        }
    }

    /** The picture a `data:<type>;base64,<bytes>` address holds. */
    private fun read(address: String): Picture? {
        val head = address.substringBefore(',', "")
        val base64 = address.substringAfter(',', "")
        if (!head.startsWith("data:") || !head.endsWith(";base64") || base64.isEmpty()) return null
        return Picture(base64, head.removePrefix("data:").removeSuffix(";base64"))
    }

    private fun end(picture: Picture?, reason: String) {
        val web = web ?: return
        this.web = null
        main.removeCallbacksAndMessages(null)
        web.stopLoading()
        web.destroy()
        if (picture == null) Log.i(TAG, "a picture was not had: $reason")
        answer(picture)
    }

    private companion object {
        const val TAG = "WebPagePicture"
        const val PORT = "imkitchenPicture"
        const val PAGE = "<!doctype html><html><head></head><body></body></html>"
        const val KINDS = "image/webp,image/jpeg,image/png,image/gif"
        const val TIMEOUT_MS = 20_000L
    }
}
