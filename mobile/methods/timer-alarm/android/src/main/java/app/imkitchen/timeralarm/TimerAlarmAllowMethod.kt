package app.imkitchen.timeralarm

import android.app.AlarmManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import app.imkitchen.timeralarm.allow.AbsTimerAlarmAllowMethodIDL
import com.tiktok.sparkling.hybridkit.service.HybridActivityStackManager
import com.tiktok.sparkling.method.registry.core.BridgePlatformType
import com.tiktok.sparkling.method.registry.core.IDLBridgeMethod
import com.tiktok.sparkling.method.registry.core.model.idl.CompletionBlock
import com.tiktok.sparkling.method.registry.core.utils.createXModel
import com.tiktok.sparkling.method.runtime.depend.BridgeBaseRuntime

/**
 * `TimerAlarm.allow()`: shows the person the setting of the system where the
 * app is let set alarms that ring on time ("Alarms & reminders"), which is
 * theirs to give from Android 14 on. `opened` is false when there is nothing
 * to ask: the app already may, or the system has no such setting. Whether
 * they gave it is what the next `TimerAlarm.schedule` says (`exact`).
 */
class TimerAlarmAllowMethod : AbsTimerAlarmAllowMethodIDL() {

    override fun handle(params: Params, callback: CompletionBlock<Result>, type: BridgePlatformType) {
        val context = BridgeBaseRuntime.applicationContext
            ?: return callback.onFailure(IDLBridgeMethod.FAIL, "Context not provided in host")
        try {
            val opened = ask(context)
            callback.onSuccess(Result::class.java.createXModel().apply { this.opened = opened })
        } catch (e: Exception) {
            callback.onFailure(IDLBridgeMethod.FAIL, "TimerAlarm.allow failed: $e")
        }
    }

    private fun ask(context: Context): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return false
        val alarms = context.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        if (alarms.canScheduleExactAlarms()) return false
        val intent = Intent(
            Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM,
            Uri.parse("package:${context.packageName}")
        )
        val activity = HybridActivityStackManager.getTopActivity()
        if (activity != null) {
            activity.runOnUiThread { activity.startActivity(intent) }
        } else {
            context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
        return true
    }
}
