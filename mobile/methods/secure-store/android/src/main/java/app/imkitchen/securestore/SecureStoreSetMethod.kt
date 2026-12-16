package app.imkitchen.securestore

import app.imkitchen.securestore.set.AbsSecureStoreSetMethodIDL
import com.tiktok.sparkling.method.registry.core.BridgePlatformType
import com.tiktok.sparkling.method.registry.core.IDLBridgeMethod
import com.tiktok.sparkling.method.registry.core.model.idl.CompletionBlock
import com.tiktok.sparkling.method.registry.core.utils.createXModel
import com.tiktok.sparkling.method.runtime.depend.BridgeBaseRuntime

/** `SecureStore.set({key, value})`: keeps the value, in place of the one the key held. */
class SecureStoreSetMethod : AbsSecureStoreSetMethodIDL() {

    override fun handle(params: Params, callback: CompletionBlock<Result>, type: BridgePlatformType) {
        val context = BridgeBaseRuntime.applicationContext
            ?: return callback.onFailure(IDLBridgeMethod.FAIL, "Context not provided in host")
        val key = params.key
        if (key.isEmpty()) {
            return callback.onFailure(IDLBridgeMethod.INVALID_PARAM, "SecureStore.set: empty key")
        }
        try {
            SecureStore.set(context, key, params.value)
            callback.onSuccess(Result::class.java.createXModel().apply { ok = true })
        } catch (e: Exception) {
            callback.onFailure(IDLBridgeMethod.FAIL, "SecureStore.set failed: $e")
        }
    }
}
