package app.imkitchen.android

data class SparklingAutolinkModule(val name: String, val androidPackage: String?, val className: String?)

object SparklingAutolink {
    val modules = listOf(
        SparklingAutolinkModule(name = "sparkling-keep-awake", androidPackage = "app.imkitchen.keepawake", className = "KeepAwakeSetEnabledMethod"),
        SparklingAutolinkModule(name = "sparkling-navigation", androidPackage = "com.tiktok.sparkling.methods.router", className = "RouterMethod"),
        SparklingAutolinkModule(name = "sparkling-picture", androidPackage = "app.imkitchen.picture", className = "PictureChooseMethod"),
        SparklingAutolinkModule(name = "sparkling-secure-store", androidPackage = "app.imkitchen.securestore", className = "SecureStoreGetMethod"),
        SparklingAutolinkModule(name = "sparkling-storage", androidPackage = "com.tiktok.sparkling.methods.storage", className = "StorageMethod"),
        SparklingAutolinkModule(name = "sparkling-timer-alarm", androidPackage = "app.imkitchen.timeralarm", className = "TimerAlarmScheduleMethod"),
        SparklingAutolinkModule(name = "sparkling-web-page", androidPackage = "app.imkitchen.webpage", className = "WebPageOpenMethod")
    )
}
