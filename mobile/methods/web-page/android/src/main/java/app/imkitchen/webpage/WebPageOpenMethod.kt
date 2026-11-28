package app.imkitchen.webpage

import android.content.Intent
import android.net.Uri
import app.imkitchen.webpage.open.AbsWebPageOpenMethodIDL
import com.tiktok.sparkling.hybridkit.service.HybridActivityStackManager
import com.tiktok.sparkling.method.registry.core.BridgePlatformType
import com.tiktok.sparkling.method.registry.core.IDLBridgeMethod
import com.tiktok.sparkling.method.registry.core.model.idl.CompletionBlock
import com.tiktok.sparkling.method.registry.core.utils.createXModel

/**
 * `WebPage.open({url, doneLabel, cancelLabel, hint, maxBytes})`: shows the
 * page at `url` to the person in a web view, for them to pass whatever its
 * site asks of a browser, and answers the page as it is shown when they say
 * it is the one (`taken`, with its `html` and the `url` it is shown at).
 * `taken = false` when they left; `tooLarge` when the page weighs more than
 * `maxBytes`, and is not handed over.
 */
class WebPageOpenMethod : AbsWebPageOpenMethodIDL() {

    override fun handle(params: Params, callback: CompletionBlock<Result>, type: BridgePlatformType) {
        val activity = HybridActivityStackManager.getTopActivity()
            ?: return callback.onFailure(IDLBridgeMethod.FAIL, "No foreground activity")
        val url = params.url.trim()
        val address = Uri.parse(url)
        if (address.scheme?.lowercase() !in WebPageActivity.SCHEMES || address.host.isNullOrEmpty()) {
            return callback.onFailure(IDLBridgeMethod.INVALID_PARAM, "WebPage.open: not the address of a page")
        }
        val maxBytes = params.maxBytes.toInt()
        if (maxBytes <= 0) {
            return callback.onFailure(IDLBridgeMethod.INVALID_PARAM, "WebPage.open: maxBytes out of bounds")
        }
        val question = WebPages.Question(url, params.doneLabel, params.cancelLabel, params.hint, maxBytes) { answer ->
            when (answer) {
                is WebPages.Answer.Taken -> callback.onSuccess(
                    Result::class.java.createXModel().apply {
                        taken = true
                        tooLarge = false
                        this.url = answer.url
                        html = answer.html
                    }
                )
                WebPages.Answer.TooLarge -> callback.onSuccess(
                    Result::class.java.createXModel().apply {
                        taken = true
                        tooLarge = true
                    }
                )
                WebPages.Answer.Left -> callback.onSuccess(
                    Result::class.java.createXModel().apply { taken = false }
                )
                is WebPages.Answer.Failed -> callback.onFailure(
                    IDLBridgeMethod.FAIL,
                    "WebPage.open failed: ${answer.reason}"
                )
            }
        }
        if (!WebPages.ask(question)) {
            return callback.onFailure(IDLBridgeMethod.FAIL, "WebPage.open: a page is already shown")
        }
        activity.runOnUiThread {
            activity.startActivity(Intent(activity, WebPageActivity::class.java))
        }
    }
}
