package app.imkitchen.picture

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.provider.MediaStore
import kotlin.concurrent.thread

/**
 * Opens the picker of the system for `Picture.choose` and is handed what the
 * user chose in it. It shows nothing itself and leaves with the answer.
 *
 * The photo picker (Android 13 and later) and the document picker before it
 * both hand back the one picture that was chosen: the app asks for no
 * permission over the others.
 */
class PictureChooserActivity : Activity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Recreated with the picker still open: its answer comes all the same.
        if (savedInstanceState != null) return
        if (PictureChooser.peek() == null) return finish()
        try {
            startActivityForResult(picker(), REQUEST_CODE)
        } catch (_: ActivityNotFoundException) {
            try {
                startActivityForResult(documents(), REQUEST_CODE)
            } catch (e: ActivityNotFoundException) {
                answer(PictureChooser.Answer.Failed("no picker on this device"))
            }
        }
    }

    private fun picker(): Intent =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*")
        } else {
            documents()
        }

    private fun documents(): Intent =
        Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE)

    @Deprecated("The platform API: this activity is not an androidx one.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQUEST_CODE) return
        val uri = data?.data
        val question = PictureChooser.peek()
        if (resultCode != RESULT_OK || uri == null || question == null) {
            return answer(PictureChooser.Answer.Left)
        }
        // Read while this activity lives: the grant over `uri` is its own.
        thread(name = "picture-choose") {
            val answer = try {
                PictureChooser.Answer.Chosen(
                    Pictures.jpeg(contentResolver, uri, question.maxSize, question.quality)
                )
            } catch (e: Exception) {
                PictureChooser.Answer.Failed(e.toString())
            } catch (e: OutOfMemoryError) {
                PictureChooser.Answer.Failed("the picture is too large to read")
            }
            runOnUiThread { answer(answer) }
        }
    }

    private fun answer(answer: PictureChooser.Answer) {
        PictureChooser.take()?.answer?.invoke(answer)
        finish()
        overridePendingTransition(0, 0)
    }

    private companion object {
        const val REQUEST_CODE = 0x91C7
    }
}
