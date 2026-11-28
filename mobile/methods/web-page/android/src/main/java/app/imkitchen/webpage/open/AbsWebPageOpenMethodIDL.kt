package app.imkitchen.webpage.open

import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodName
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamField
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamModel
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodResultModel
import com.tiktok.sparkling.method.registry.core.base.AbsSparklingIDLMethod
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseParamModel
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseResultModel

/** IDL of `WebPage.open`; see `WebPageOpenMethod` for the semantics. */
abstract class AbsWebPageOpenMethodIDL :
    AbsSparklingIDLMethod<AbsWebPageOpenMethodIDL.Params, AbsWebPageOpenMethodIDL.Result>() {

    @IDLMethodName(
        name = "WebPage.open",
        params = ["url", "doneLabel", "cancelLabel", "hint", "maxBytes"],
        results = ["taken", "tooLarge", "url", "html"]
    )
    final override val name: String = "WebPage.open"

    @IDLMethodParamModel
    interface Params : IDLMethodBaseParamModel {

        /** The address of the page to show, http or https. */
        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "url")
        val url: String

        /** What the button that takes the page says. */
        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "doneLabel")
        val doneLabel: String

        /** What the button that leaves without taking it says. */
        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "cancelLabel")
        val cancelLabel: String

        /** A line said above the page: what to do there. */
        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "hint")
        val hint: String?

        /** The most the page may weigh, in bytes of UTF-8. */
        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "maxBytes")
        val maxBytes: Number
    }

    @IDLMethodResultModel
    interface Result : IDLMethodBaseResultModel {

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "taken")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "taken")
        var taken: Boolean?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "tooLarge")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "tooLarge")
        var tooLarge: Boolean?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "url")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "url")
        var url: String?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "html")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "html")
        var html: String?
    }
}
