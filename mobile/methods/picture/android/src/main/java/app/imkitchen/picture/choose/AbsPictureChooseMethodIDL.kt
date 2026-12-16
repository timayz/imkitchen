package app.imkitchen.picture.choose

import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodName
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamField
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamModel
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodResultModel
import com.tiktok.sparkling.method.registry.core.base.AbsSparklingIDLMethod
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseParamModel
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseResultModel

/** IDL of `Picture.choose`; see `PictureChooseMethod` for the semantics. */
abstract class AbsPictureChooseMethodIDL :
    AbsSparklingIDLMethod<AbsPictureChooseMethodIDL.Params, AbsPictureChooseMethodIDL.Result>() {

    @IDLMethodName(
        name = "Picture.choose",
        params = ["maxSize", "quality"],
        results = ["chosen", "base64", "mimeType", "width", "height"]
    )
    final override val name: String = "Picture.choose"

    @IDLMethodParamModel
    interface Params : IDLMethodBaseParamModel {

        /** The most pixels the answer holds on its longest side. */
        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "maxSize")
        val maxSize: Number

        /** JPEG quality, 1 to 100. */
        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "quality")
        val quality: Number
    }

    @IDLMethodResultModel
    interface Result : IDLMethodBaseResultModel {

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "chosen")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "chosen")
        var chosen: Boolean?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "base64")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "base64")
        var base64: String?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "mimeType")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "mimeType")
        var mimeType: String?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "width")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "width")
        var width: Number?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "height")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "height")
        var height: Number?
    }
}
