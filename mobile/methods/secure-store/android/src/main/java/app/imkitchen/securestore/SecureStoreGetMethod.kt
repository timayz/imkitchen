package app.imkitchen.securestore

import app.imkitchen.securestore.get.AbsSecureStoreGetMethodIDL
import com.tiktok.sparkling.method.registry.core.BridgePlatformType
import com.tiktok.sparkling.method.registry.core.IDLBridgeMethod
import com.tiktok.sparkling.method.registry.core.model.idl.CompletionBlock
import com.tiktok.sparkling.method.registry.core.utils.createXModel
import com.tiktok.sparkling.method.runtime.depend.BridgeBaseRuntime

/** `SecureStore.get({key})`: what the key holds, `found = false` when nothing. */
class SecureStoreGetMethod : AbsSecureStoreGetMethodIDL() {

    override fun handle(params: Params, callback: CompletionBlock<Result>, type: BridgePlatformType) {
        val context = BridgeBaseRuntime.applicationContext
            ?: return callback.onFailure(IDLBridgeMethod.FAIL, "Context not provided in host")
        val key = params.key
        if (key.isEmpty()) {
            return callback.onFailure(IDLBridgeMethod.INVALID_PARAM, "SecureStore.get: empty key")
        }
        try {
            val held = SecureStore.get(context, key)
            callback.onSuccess(
                Result::class.java.createXModel().apply {
                    found = held != null
                    value = held
                }
            )
        } catch (e: Exception) {
            callback.onFailure(IDLBridgeMethod.FAIL, "SecureStore.get failed: $e")
        }
    }
}
