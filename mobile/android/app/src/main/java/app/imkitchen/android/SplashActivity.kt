// Copyright (c) 2025 TikTok Pte. Ltd.
// Licensed under the Apache License Version 2.0 that can be found in the
// LICENSE file in the root directory of this source tree.
package app.imkitchen.android

import android.os.Bundle
import androidx.appcompat.app.AppCompatActivity

class SplashActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // `singleTask` + `finish()` below: once the app is running this
        // activity is gone from the task, so an icon or notification tap
        // recreates it *on top* of the live containers. Opening main again
        // from there would bury the screen the user was on under a second
        // one; the task is already in front, so just leave.
        if (!isTaskRoot) {
            finish()
            return
        }
        // A debug build opens the page it is asked for instead: the component
        // gallery, without a tap (`adb shell am start -n
        // app.imkitchen.android/.SplashActivity --es page "gallery?section=buttons"`).
        val page = if (BuildConfig.DEBUG) intent.getStringExtra("page") else null
        if (page != null) HostPages.openAt(this, page) else HostPages.openMain(this)
        finish()
    }
}
