package app.imkitchen.webpage

/**
 * What `WebPage.open` waits for while the page is shown. One at a time: the
 * page covers the screen that asked. It lives in memory, so a process killed
 * behind the page forgets the question with the screen that asked it.
 */
internal object WebPages {

    sealed interface Answer {
        /** The page as it was shown, and the address it was shown at. */
        class Taken(val url: String, val html: String) : Answer
        /** The page weighs more than what was asked for at most. */
        object TooLarge : Answer
        /** The person left without taking the page. */
        object Left : Answer
        class Failed(val reason: String) : Answer
    }

    class Question(
        val url: String,
        val doneLabel: String,
        val cancelLabel: String,
        val hint: String?,
        val maxBytes: Int,
        val answer: (Answer) -> Unit
    )

    private var pending: Question? = null

    /** `false` when a page is already shown. */
    @Synchronized
    fun ask(question: Question): Boolean {
        if (pending != null) return false
        pending = question
        return true
    }

    /** The question the page shown answers, which it then no longer waits for. */
    @Synchronized
    fun take(): Question? = pending.also { pending = null }

    @Synchronized
    fun peek(): Question? = pending
}
