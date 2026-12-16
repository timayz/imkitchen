// Copyright (c) 2025 TikTok Pte. Ltd.
// Licensed under the Apache License Version 2.0 that can be found in the
// LICENSE file in the root directory of this source tree.
package app.imkitchen.android

import android.app.Activity
import android.app.Application
import android.content.Intent
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Bundle
import android.view.View
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

import com.facebook.drawee.backends.pipeline.Fresco
import com.facebook.imagepipeline.core.ImagePipelineConfig
import com.facebook.imagepipeline.memory.PoolConfig
import com.facebook.imagepipeline.memory.PoolFactory
import com.lynx.tasm.LynxEnv
import com.lynx.tasm.behavior.Behavior
import com.lynx.tasm.behavior.LynxContext
import com.lynx.tasm.behavior.ui.LynxUI
import com.tiktok.sparkling.SparklingActivity
import com.tiktok.sparkling.SparklingContextTransferStation
import com.tiktok.sparkling.hybridkit.HybridKit
import com.tiktok.sparkling.hybridkit.config.BaseInfoConfig
import com.tiktok.sparkling.hybridkit.config.SparklingHybridConfig
import com.tiktok.sparkling.hybridkit.config.SparklingLynxConfig
import com.tiktok.sparkling.method.registry.core.SparklingBridgeManager
import com.tiktok.sparkling.method.router.close.RouterCloseMethod
import com.tiktok.sparkling.method.router.open.RouterOpenMethod
import com.tiktok.sparkling.method.router.utils.RouterProvider
import com.tiktok.sparkling.method.storage.getItem.StorageGetItemMethod
import com.tiktok.sparkling.method.storage.removeItem.StorageRemoveItemMethod
import com.tiktok.sparkling.method.storage.setItem.StorageSetItemMethod
import app.imkitchen.keepawake.KeepAwakeSetEnabledMethod
import app.imkitchen.picture.PictureChooseMethod
import app.imkitchen.securestore.SecureStoreGetMethod
import app.imkitchen.securestore.SecureStoreRemoveMethod
import app.imkitchen.securestore.SecureStoreSetMethod
import app.imkitchen.timeralarm.TimerAlarmAllowMethod
import app.imkitchen.timeralarm.TimerAlarmCancelMethod
import app.imkitchen.timeralarm.TimerAlarmScheduleMethod
import app.imkitchen.webpage.WebPageOpenMethod
import app.imkitchen.webpage.WebPagePictureMethod


class SparklingApplication : Application() {

    override fun onCreate() {
        super.onCreate()
        initFresco()
        initSparkling()
        registerActivityLifecycleCallbacks(RestartAfterProcessDeath())
        registerActivityLifecycleCallbacks(BetweenTheSystemBars())
    }

    /**
     * From Android 15 on, an app that targets it is drawn over the whole
     * screen, under the status bar, the navigation bar and the keyboard. The
     * pages are written for a container that sits between them (their insets
     * are 0 on Android, src/lib/device.ts): the content of every activity is
     * held there, over the ground of the design, which is what shows behind
     * the bars. Before Android 15 the system does it, and this does nothing.
     */
    private class BetweenTheSystemBars : ActivityLifecycleCallbacks {
        // Once the activity has set its content, not before: asking for it
        // earlier fixes the window before the activity is done asking for
        // its features.
        override fun onActivityPostCreated(activity: Activity, savedInstanceState: Bundle?) {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return
            // The splash and a share show nothing of their own: they hand
            // over to a page and leave.
            if (activity.isFinishing) return
            val window = activity.window
            val content = activity.findViewById<View>(android.R.id.content) ?: return
            window.setBackgroundDrawable(ColorDrawable(Color.parseColor(HostPages.ground(activity))))
            val night = HostPages.night(activity)
            WindowCompat.getInsetsController(window, content).apply {
                isAppearanceLightStatusBars = !night
                isAppearanceLightNavigationBars = !night
            }
            ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
                val bars = insets.getInsets(
                    WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
                )
                val keyboard = insets.getInsets(WindowInsetsCompat.Type.ime())
                view.setPadding(bars.left, bars.top, bars.right, maxOf(bars.bottom, keyboard.bottom))
                WindowInsetsCompat.CONSUMED
            }
            ViewCompat.requestApplyInsets(content)
        }

        override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {}
        override fun onActivityStarted(activity: Activity) {}
        override fun onActivityResumed(activity: Activity) {}
        override fun onActivityPaused(activity: Activity) {}
        override fun onActivityStopped(activity: Activity) {}
        override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
        override fun onActivityDestroyed(activity: Activity) {}
    }

    /**
     * A `SparklingActivity` finds its page through an in-memory transfer
     * station keyed by an intent extra. When Android recreates the task's top
     * activity after the process was killed in the background, the station is
     * empty and the container renders a bare "Sparkling Page". Start over
     * from the splash instead, which opens the main page again.
     */
    private class RestartAfterProcessDeath : ActivityLifecycleCallbacks {
        override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {
            if (activity !is SparklingActivity || savedInstanceState == null) return
            val id = activity.intent?.getStringExtra(CONTAINER_ID_EXTRA)
            if (id != null && SparklingContextTransferStation.getSparklingContext(id) != null) return
            activity.startActivity(
                Intent(activity, SplashActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
            )
        }

        override fun onActivityStarted(activity: Activity) {}
        override fun onActivityResumed(activity: Activity) {}
        override fun onActivityPaused(activity: Activity) {}
        override fun onActivityStopped(activity: Activity) {}
        override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
        override fun onActivityDestroyed(activity: Activity) {}

        private companion object {
            /** The extra `SparklingActivity.onCreate` reads (Sparkling 2.0.1). */
            const val CONTAINER_ID_EXTRA = "SparklingContextContainerId"
        }
    }

    private fun initFresco() {
        val factory = PoolFactory(PoolConfig.newBuilder().build())
        val builder = ImagePipelineConfig.newBuilder(applicationContext).setPoolFactory(factory)
        Fresco.initialize(applicationContext, builder.build())
    }

    private fun initSparkling() {
        initHybridKit()
        initSparklingMethods()
    }


    private fun initHybridKit() {
        HybridKit.init(this)
        val baseInfoConfig = BaseInfoConfig(isDebug = BuildConfig.DEBUG)
        val lynxConfig = SparklingLynxConfig.build(this) {
            // The bundled Lynx has no `<input>`: the host provides it.
            addBehaviors(listOf(
                object : Behavior("input", false) {
                    override fun createUI(context: LynxContext?): LynxUI<*>? {
                        return LynxInputComponent(context)
                    }
                }
            ))
            setTemplateProvider(BuiltinTemplateProvider(this@SparklingApplication))
        }
        val hybridConfig = SparklingHybridConfig.build(baseInfoConfig) {
            setLynxConfig(lynxConfig)
        }
        HybridKit.setHybridConfig(hybridConfig, this)
        HybridKit.initLynxKit()
        HostFonts.register(this)
        // `LynxInputComponent` has no generated props setter (the Lynx
        // annotation processor is not part of this build): its props are set
        // by reflection, which a release build does on its own and a debug
        // build refuses unless told, leaving every `<input>` out of the page.
        LynxEnv.inst().setCheckPropsSetter(false)
    }

    // Every Sparkling Method package linked by `sparkling autolink` (see
    // SparklingAutolink.kt) still has to be registered with the bridge here.
    private fun initSparklingMethods() {
        // sparkling-navigation
        SparklingBridgeManager.registerIDLMethod(RouterOpenMethod::class.java)
        SparklingBridgeManager.registerIDLMethod(RouterCloseMethod::class.java)
        RouterProvider.hostRouterDepend = SparklingHostRouterDepend()
        // sparkling-storage (SharedPreferences-backed)
        SparklingBridgeManager.registerIDLMethod(StorageGetItemMethod::class.java)
        SparklingBridgeManager.registerIDLMethod(StorageSetItemMethod::class.java)
        SparklingBridgeManager.registerIDLMethod(StorageRemoveItemMethod::class.java)
        // methods/keep-awake (the screen stays on while cooking)
        SparklingBridgeManager.registerIDLMethod(KeepAwakeSetEnabledMethod::class.java)
        // methods/picture (the photo picker of the system, for a recipe's picture)
        SparklingBridgeManager.registerIDLMethod(PictureChooseMethod::class.java)
        // methods/secure-store (the session, sealed by the Android Keystore)
        SparklingBridgeManager.registerIDLMethod(SecureStoreGetMethod::class.java)
        SparklingBridgeManager.registerIDLMethod(SecureStoreSetMethod::class.java)
        SparklingBridgeManager.registerIDLMethod(SecureStoreRemoveMethod::class.java)
        // methods/timer-alarm (a cooking timer rings through AlarmManager)
        SparklingBridgeManager.registerIDLMethod(TimerAlarmScheduleMethod::class.java)
        SparklingBridgeManager.registerIDLMethod(TimerAlarmCancelMethod::class.java)
        SparklingBridgeManager.registerIDLMethod(TimerAlarmAllowMethod::class.java)
        // methods/web-page (a page shown to the person, for a site that refuses the api)
        SparklingBridgeManager.registerIDLMethod(WebPageOpenMethod::class.java)
        SparklingBridgeManager.registerIDLMethod(WebPagePictureMethod::class.java)
    }
}
