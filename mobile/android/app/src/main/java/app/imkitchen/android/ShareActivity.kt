package app.imkitchen.android

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * What another app shares a page with (the share sheet of a browser): the
 * page becomes a recipe to import. It shows nothing itself: it opens the
 * import screen on the address it was handed, and leaves.
 *
 * `singleTask`, as `SplashActivity` is: the screen opens in the task of the
 * app, on top of what the user left there, and not in the browser's. With
 * no task yet, the app starts under it.
 */
class ShareActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState == null) {
            if (isTaskRoot) HostPages.openMain(this)
            val url = sharedUrl(intent)
            HostPages.push(this, IMPORT, if (url == null) emptyMap() else mapOf("url" to url))
        }
        finish()
    }

    internal companion object {
        const val IMPORT = "recipe-import"

        private val ADDRESS = Regex("https?://\\S+", RegexOption.IGNORE_CASE)

        /**
         * The address in what was shared, when there is one: a browser hands
         * it over as text, some with the title of the page before it.
         */
        fun sharedUrl(intent: Intent?): String? {
            if (intent?.action != Intent.ACTION_SEND) return null
            val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString() ?: return null
            return ADDRESS.find(text)?.value
        }
    }
}
