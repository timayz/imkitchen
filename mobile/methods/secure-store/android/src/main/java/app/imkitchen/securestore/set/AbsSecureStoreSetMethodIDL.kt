package app.imkitchen.securestore.set

import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodName
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamField
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamModel
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodResultModel
import com.tiktok.sparkling.method.registry.core.base.AbsSparklingIDLMethod
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseParamModel
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseResultModel

/** IDL of `SecureStore.set`; see `SecureStore` for the semantics. */
abstract class AbsSecureStoreSetMethodIDL :
    AbsSparklingIDLMethod<AbsSecureStoreSetMethodIDL.Params, AbsSecureStoreSetMethodIDL.Result>() {

    @IDLMethodName(name = "SecureStore.set", params = ["key", "value"], results = ["ok"])
    final override val name: String = "SecureStore.set"

    @IDLMethodParamModel
    interface Params : IDLMethodBaseParamModel {

        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "key")
        val key: String

        @get:IDLMethodParamField(required = true, isGetter = true, keyPath = "value")
        val value: String
    }

    @IDLMethodResultModel
    interface Result : IDLMethodBaseResultModel {

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "ok")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "ok")
        var ok: Boolean?
    }
}
