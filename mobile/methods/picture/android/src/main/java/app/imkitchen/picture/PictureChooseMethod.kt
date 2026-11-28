package app.imkitchen.picture

import android.content.Intent
import app.imkitchen.picture.choose.AbsPictureChooseMethodIDL
import com.tiktok.sparkling.hybridkit.service.HybridActivityStackManager
import com.tiktok.sparkling.method.registry.core.BridgePlatformType
import com.tiktok.sparkling.method.registry.core.IDLBridgeMethod
import com.tiktok.sparkling.method.registry.core.model.idl.CompletionBlock
import com.tiktok.sparkling.method.registry.core.utils.createXModel

/**
 * `Picture.choose({maxSize, quality})`: opens the photo picker of the system
 * and answers the one picture the user chose in it, as a JPEG no larger than
 * `maxSize` on its longest side. `chosen = false` when they left the picker
 * without choosing.
 */
class PictureChooseMethod : AbsPictureChooseMethodIDL() {

    override fun handle(params: Params, callback: CompletionBlock<Result>, type: BridgePlatformType) {
        val activity = HybridActivityStackManager.getTopActivity()
            ?: return callback.onFailure(IDLBridgeMethod.FAIL, "No foreground activity")
        val maxSize = params.maxSize.toInt()
        val quality = params.quality.toInt()
        if (maxSize <= 0 || quality !in 1..100) {
            return callback.onFailure(IDLBridgeMethod.INVALID_PARAM, "Picture.choose: maxSize or quality out of bounds")
        }
        val asked = PictureChooser.ask(maxSize, quality) { answer ->
            when (answer) {
                is PictureChooser.Answer.Chosen -> callback.onSuccess(
                    Result::class.java.createXModel().apply {
                        chosen = true
                        base64 = answer.picture.base64
                        mimeType = "image/jpeg"
                        width = answer.picture.width
                        height = answer.picture.height
                    }
                )
                PictureChooser.Answer.Left -> callback.onSuccess(
                    Result::class.java.createXModel().apply { chosen = false }
                )
                is PictureChooser.Answer.Failed -> callback.onFailure(
                    IDLBridgeMethod.FAIL,
                    "Picture.choose failed: ${answer.reason}"
                )
            }
        }
        if (!asked) {
            return callback.onFailure(IDLBridgeMethod.FAIL, "Picture.choose: a picker is already open")
        }
        activity.runOnUiThread {
            activity.startActivity(Intent(activity, PictureChooserActivity::class.java))
        }
    }
}
