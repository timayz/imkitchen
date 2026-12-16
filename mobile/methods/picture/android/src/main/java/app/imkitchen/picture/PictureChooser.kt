package app.imkitchen.picture

/**
 * What `Picture.choose` waits for while the picker is open. One at a time:
 * the picker covers the page that asked. It lives in memory, so a process
 * killed behind the picker forgets the question with the page that asked it.
 */
internal object PictureChooser {

    sealed interface Answer {
        class Chosen(val picture: Pictures.Jpeg) : Answer
        /** The user left the picker without choosing. */
        object Left : Answer
        class Failed(val reason: String) : Answer
    }

    class Question(val maxSize: Int, val quality: Int, val answer: (Answer) -> Unit)

    private var pending: Question? = null

    /** `false` when a picker is already open. */
    @Synchronized
    fun ask(maxSize: Int, quality: Int, answer: (Answer) -> Unit): Boolean {
        if (pending != null) return false
        pending = Question(maxSize, quality, answer)
        return true
    }

    /** The question the open picker answers, which it then no longer waits for. */
    @Synchronized
    fun take(): Question? = pending.also { pending = null }

    @Synchronized
    fun peek(): Question? = pending
}
