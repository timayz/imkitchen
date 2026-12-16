package app.imkitchen.timeralarm.allow

import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodName
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamField
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodParamModel
import com.tiktok.sparkling.method.registry.core.annotation.IDLMethodResultModel
import com.tiktok.sparkling.method.registry.core.base.AbsSparklingIDLMethod
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseParamModel
import com.tiktok.sparkling.method.registry.core.model.idl.IDLMethodBaseResultModel

/** IDL of `TimerAlarm.allow`; see `TimerAlarmAllowMethod`. */
abstract class AbsTimerAlarmAllowMethodIDL :
    AbsSparklingIDLMethod<AbsTimerAlarmAllowMethodIDL.Params, AbsTimerAlarmAllowMethodIDL.Result>() {

    @IDLMethodName(name = "TimerAlarm.allow", params = [], results = ["opened"])
    final override val name: String = "TimerAlarm.allow"

    @IDLMethodParamModel
    interface Params : IDLMethodBaseParamModel

    @IDLMethodResultModel
    interface Result : IDLMethodBaseResultModel {

        @get:IDLMethodParamField(required = false, isGetter = true, keyPath = "opened")
        @set:IDLMethodParamField(required = false, isGetter = false, keyPath = "opened")
        var opened: Boolean?
    }
}
