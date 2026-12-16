package app.imkitchen.securestore.get

import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodName
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamField
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamModel
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodResultModel
import com.tiktok.sparkling.method.registry.core.base.AbsSparklingIDLMethod
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseParamModel
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseResultModel

/** IDL of `SecureStore.get`; see `SecureStore` for the semantics. */
abstract class AbsSecureStoreGetMethodIDL :
    AbsSparklingIDLMethod<AbsSecureStoreGetMethodIDL.Params, AbsSecureStoreGetMethodIDL.Result>() {

    @IDLMethodName(name = "SecureStore.get", params = ["key"], results = ["found", "value"])
    final override val name: String = "SecureStore.get"

    @IDLMethodParamModel
    interface Params : IDLMethodBaseParamModel {

        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "key")
        val key: String
    }

    @IDLMethodResultModel
    interface Result : IDLMethodBaseResultModel {

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "found")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "found")
        var found: Boolean?

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "value")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "value")
        var value: String?
    }
}
