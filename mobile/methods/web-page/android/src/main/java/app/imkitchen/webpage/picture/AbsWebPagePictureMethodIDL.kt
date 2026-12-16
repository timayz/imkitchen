package app.imkitchen.webpage.picture

import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodName
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamField
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamModel
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodResultModel
import com.tiktok.sparkling.method.registry.core.base.AbsSparklingIDLMethod
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseParamModel
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseResultModel

/** IDL of `WebPage.picture`; see `WebPagePictureMethod` for the semantics. */
abstract class AbsWebPagePictureMethodIDL :
    AbsSparklingIDLMethod<AbsWebPagePictureMethodIDL.Params, AbsWebPagePictureMethodIDL.Result>() {

    @IDLMethodName(
        name = "WebPage.picture",
        params = ["url", "maxBytes"],
        results = ["had", "base64", "mimeType"]
    )
    final override val name: String = "WebPage.picture"

    @IDLMethodParamModel
    interface Params : IDLMethodBaseParamModel {

        /** The address of the picture, http or https. */
        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "url")
        val url: String

        /** The most the picture may weigh, in bytes. */
        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "maxBytes")
        val maxBytes: Number
    }

    @IDLMethodResultModel
    interface Result : IDLMethodBaseResultModel {

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "had")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "had")
        var had: Boolean?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "base64")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "base64")
        var base64: String?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "mimeType")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "mimeType")
        var mimeType: String?
    }
}
