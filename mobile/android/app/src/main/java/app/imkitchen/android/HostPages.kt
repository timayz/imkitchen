package app.imkitchen.android

import android.content.Context
import android.content.res.Configuration
import android.net.Uri
import com.tiktok.sparkling.Sparkling
import com.tiktok.sparkling.SparklingContext

/**
 * The pages the host opens itself, when no page asked: the one the app
 * starts on (`SplashActivity`) and the one a share lands on
 * (`ShareActivity`). A page opens the others (src/lib/nav.ts).
 */
internal object HostPages {

    /** The page the app starts on: the tabs, or the sign-in form. */
    fun openMain(context: Context) {
        open(context, scheme(context, "main").build(), initData = "{ \"initial_data\":{}}")
    }

    /**
     * A page on top of the others, as `push` of src/lib/nav.ts opens it:
     * `params` are what the page reads with `pageParams()`.
     */
    fun push(context: Context, bundle: String, params: Map<String, String> = emptyMap()) {
        val scheme = scheme(context, bundle)
            .appendQueryParameter("status_font_mode", if (night(context)) "light" else "dark")
        params.forEach { (name, value) -> scheme.appendQueryParameter(name, value) }
        open(context, scheme.build())
    }

    /** `page` is a bundle and what it is opened with: `gallery?section=buttons`. */
    fun openAt(context: Context, page: String) {
        val asked = Uri.parse("hybrid://page/$page")
        push(
            context,
            asked.lastPathSegment ?: "main",
            asked.queryParameterNames.associateWith { asked.getQueryParameter(it) ?: "" },
        )
    }

    private fun scheme(context: Context, bundle: String): Uri.Builder {
        // What the container shows until the page has rendered.
        val ground = ground(context)
        return Uri.parse("hybrid://lynxview_page").buildUpon()
            .appendQueryParameter("bundle", "$bundle.lynx.bundle")
            .appendQueryParameter("hide_nav_bar", "1")
            .appendQueryParameter("hide_loading", "1")
            .appendQueryParameter("screen_orientation", "portrait")
            .appendQueryParameter("container_bg_color", ground)
            .appendQueryParameter("loading_bg_color", ground)
    }

    /**
     * The ground of the design tokens (design/tokens.toml, which a test holds
     * this to), in the theme of the system.
     */
    fun ground(context: Context): String = if (night(context)) "#100f0e" else "#fdf6ec"

    fun night(context: Context): Boolean =
        context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK ==
            Configuration.UI_MODE_NIGHT_YES

    private fun open(context: Context, scheme: Uri, initData: String? = null) {
        val page = SparklingContext()
        page.scheme = scheme.toString()
        page.runtimeInfo[SparklingHostRouterDepend.PAGE_QUERY] =
            SparklingHostRouterDepend.pageQuery(scheme)
        initData?.let { page.withInitData(it) }
        Sparkling.build(context, page).navigate()
    }
}
