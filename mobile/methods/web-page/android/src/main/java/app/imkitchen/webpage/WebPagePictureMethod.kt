package app.imkitchen.webpage

import android.net.Uri
import app.imkitchen.webpage.picture.AbsWebPagePictureMethodIDL
import com.tiktok.sparkling.hybridkit.service.HybridActivityStackManager
import com.tiktok.sparkling.method.registry.core.BridgePlatformType
import com.tiktok.sparkling.method.registry.core.IDLBridgeMethod
import com.tiktok.sparkling.method.registry.core.model.idl.CompletionBlock
import com.tiktok.sparkling.method.registry.core.utils.createXModel

/**
 * `WebPage.picture({url, maxBytes})`: fetches the picture at `url` the way
 * the web view fetches those of a page it shows, and answers it (`had`,
 * with its `base64` and `mimeType`). `had = false` when its site did not
 * give it, or when it weighs more than `maxBytes`: a picture is something a
 * recipe goes without.
 */
class WebPagePictureMethod : AbsWebPagePictureMethodIDL() {

    override fun handle(params: Params, callback: CompletionBlock<Result>, type: BridgePlatformType) {
        val activity = HybridActivityStackManager.getTopActivity()
            ?: return callback.onFailure(IDLBridgeMethod.FAIL, "No foreground activity")
        val url = params.url.trim()
        val address = Uri.parse(url)
        val scheme = address.scheme?.lowercase()
        val site = address.encodedAuthority
        if (scheme !in WebPageActivity.SCHEMES || address.host.isNullOrEmpty() || site == null) {
            return callback.onFailure(IDLBridgeMethod.INVALID_PARAM, "WebPage.picture: not the address of a picture")
        }
        val maxBytes = params.maxBytes.toInt()
        if (maxBytes <= 0) {
            return callback.onFailure(IDLBridgeMethod.INVALID_PARAM, "WebPage.picture: maxBytes out of bounds")
        }
        val context = activity.applicationContext
        activity.runOnUiThread {
            PictureFetch(context, "$scheme://$site/", url, maxBytes) { picture ->
                callback.onSuccess(
                    Result::class.java.createXModel().apply {
                        had = picture != null
                        base64 = picture?.base64
                        mimeType = picture?.mimeType
                    }
                )
            }.start()
        }
    }
}
