package app.imkitchen.picture

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.util.Base64
import java.io.ByteArrayOutputStream
import java.io.IOException
import kotlin.math.max

/** Reads what the picker hands back and makes of it what the app uploads. */
internal object Pictures {

    class Jpeg(val base64: String, val width: Int, val height: Int)

    /**
     * The picture at `uri` as a JPEG of `quality`, upright, scaled down to
     * `maxSize` on its longest side when it is larger, never enlarged.
     */
    fun jpeg(resolver: ContentResolver, uri: Uri, maxSize: Int, quality: Int): Jpeg {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        resolver.openInputStream(uri).use { BitmapFactory.decodeStream(it, null, bounds) }
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) throw IOException("not a picture")

        // Decoded at the power of two above what is asked, scaled the rest of the way.
        var sample = 1
        while (max(bounds.outWidth, bounds.outHeight) / (sample * 2) >= maxSize) sample *= 2
        val options = BitmapFactory.Options().apply { inSampleSize = sample }
        val decoded = resolver.openInputStream(uri).use { BitmapFactory.decodeStream(it, null, options) }
            ?: throw IOException("not a picture")

        val longest = max(decoded.width, decoded.height)
        val scale = if (longest > maxSize) maxSize.toFloat() / longest else 1f
        val matrix = Matrix().apply {
            postScale(scale, scale)
            postConcat(upright(resolver, uri))
        }
        val turned = Bitmap.createBitmap(decoded, 0, 0, decoded.width, decoded.height, matrix, true)
        if (turned !== decoded) decoded.recycle()

        // A JPEG has no transparency: what is see-through is shown on white.
        val flat = if (turned.hasAlpha()) {
            Bitmap.createBitmap(turned.width, turned.height, Bitmap.Config.ARGB_8888).also {
                Canvas(it).apply {
                    drawColor(Color.WHITE)
                    drawBitmap(turned, 0f, 0f, null)
                }
                turned.recycle()
            }
        } else {
            turned
        }

        val bytes = ByteArrayOutputStream()
        flat.compress(Bitmap.CompressFormat.JPEG, quality, bytes)
        val jpeg = Jpeg(Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP), flat.width, flat.height)
        flat.recycle()
        return jpeg
    }

    /** What turns the pixels the way the camera says the picture was held. */
    private fun upright(resolver: ContentResolver, uri: Uri): Matrix {
        val matrix = Matrix()
        val orientation = try {
            resolver.openInputStream(uri).use { stream ->
                stream?.let {
                    ExifInterface(it).getAttributeInt(
                        ExifInterface.TAG_ORIENTATION,
                        ExifInterface.ORIENTATION_NORMAL
                    )
                }
            } ?: ExifInterface.ORIENTATION_NORMAL
        } catch (_: IOException) {
            ExifInterface.ORIENTATION_NORMAL
        }
        when (orientation) {
            ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.postScale(-1f, 1f)
            ExifInterface.ORIENTATION_ROTATE_180 -> matrix.postRotate(180f)
            ExifInterface.ORIENTATION_FLIP_VERTICAL -> matrix.postScale(1f, -1f)
            ExifInterface.ORIENTATION_TRANSPOSE -> {
                matrix.postRotate(90f)
                matrix.postScale(-1f, 1f)
            }
            ExifInterface.ORIENTATION_ROTATE_90 -> matrix.postRotate(90f)
            ExifInterface.ORIENTATION_TRANSVERSE -> {
                matrix.postRotate(270f)
                matrix.postScale(-1f, 1f)
            }
            ExifInterface.ORIENTATION_ROTATE_270 -> matrix.postRotate(270f)
        }
        return matrix
    }
}
