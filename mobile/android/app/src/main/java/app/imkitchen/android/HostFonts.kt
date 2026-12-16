package app.imkitchen.android

import android.content.Context
import android.content.res.AssetManager
import android.graphics.Typeface
import com.lynx.tasm.behavior.shadow.text.TypefaceCache

/**
 * The fonts of the design, which come with the app once (`fonts/` of its
 * assets, where a build of the bundles puts them) instead of inside every
 * bundle. A stylesheet names a font by the name of its file
 * (`font-family: 'Inter-Regular'`, the `--font-*` of the tokens) and
 * declares none: Lynx asks here the first time it draws with one, and the
 * text is in it from the first frame.
 */
internal class HostFonts private constructor(private val assets: AssetManager) :
    TypefaceCache.LazyProvider {

    /** The file of each font the app came with, by the name of the font. */
    private val files: Map<String, String> =
        (assets.list(DIRECTORY) ?: emptyArray())
            .filter { it.endsWith(".ttf") || it.endsWith(".otf") }
            .associateBy { it.substringBeforeLast('.') }

    /**
     * A file is one weight, whatever the style asked: a heavier text names a
     * heavier font, and Android never thickens one on its own.
     */
    override fun getTypeface(fontFamilyName: String?, style: Int): Typeface? {
        val file = files[fontFamilyName] ?: return null
        return try {
            Typeface.createFromAsset(assets, "$DIRECTORY/$file")
        } catch (_: RuntimeException) {
            null
        }
    }

    companion object {
        private const val DIRECTORY = "fonts"

        /** Before a page is opened. */
        fun register(context: Context) {
            TypefaceCache.addLazyProvider(HostFonts(context.applicationContext.assets))
        }
    }
}
