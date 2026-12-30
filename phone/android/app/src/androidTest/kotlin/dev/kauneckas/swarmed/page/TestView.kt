package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.rust.Answer
import org.json.JSONObject
import java.io.FileInputStream

/** What a host has for the frames of a page in these tests: documents with `view.js` in them. */
object TestView {
    /** Word for word what a host sends with an agent's view: `VIEW_POLICY` in `crates/core`. */
    private const val OF_A_VIEW =
        "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; " +
            "img-src data:; font-src data:; form-action 'none'; base-uri 'none'"

    private const val OF_EACH =
        "sandbox allow-scripts; frame-ancestors https://app.swarmed.invalid"

    /** An agent's view, with [more] of its own in it. */
    fun view(more: String = ""): Answer = document(more, OF_A_VIEW, "()")

    /** An MCP app whose server declared these, each by its name and port, as a host sends it. */
    fun app(
        vararg declared: String,
        more: String = "",
    ): Answer {
        val https = declared.joinToString(" ") { "https://$it" }
        val connect = declared.joinToString(" ") { "https://$it wss://$it" }.ifEmpty { "'none'" }
        val policy =
            "default-src 'none'; form-action 'none'; object-src 'none'; frame-src 'none'; " +
                "script-src 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval' $https; " +
                "style-src 'unsafe-inline' $https; img-src data: blob: $https; " +
                "font-src data: $https; media-src data: blob: $https; " +
                "connect-src $connect; base-uri 'none'"
        return document(more, policy, declared.joinToString(" ", "(", ")") { "\"https://$it\"" })
    }

    /** The very check that a host hands out, as it does so: `DocumentPolicy::of_check` there. */
    fun check(): Answer {
        val policy = "$OF_A_VIEW; connect-src $VIEWS_ADDRESS"
        val check =
            InstrumentationRegistry
                .getInstrumentation()
                .context.assets
                .open("check.html")
        return answer(check.use { it.readBytes() }, policy, "()")
    }

    private fun document(
        more: String,
        policy: String,
        list: String,
    ): Answer {
        val scripts = listOf("add.js", "ways.js", "unused.js", "view.js").map(::textOf)
        // The scripts are one here, and what makes each strict may stand only at the top.
        val script = scripts.joinToString("\n").replace("\"use strict\";", "")
        val worker = "const workerText = ${JSONObject.quote(textOf("worker.js"))};"
        val html =
            """<!doctype html><html><head></head><body><div id="place"></div>""" +
                "<script>$worker\n$script\n$more</script></body></html>"
        return answer(html.toByteArray(), policy, list)
    }

    private fun answer(
        body: ByteArray,
        policy: String,
        list: String,
    ): Answer {
        val headers =
            mapOf(
                "Content-Type" to "text/html; charset=utf-8",
                "Content-Security-Policy" to "$policy; $OF_EACH",
                "Connection-Allowlist" to list,
            )
        return Answer(200, headers, body)
    }

    private fun textOf(file: String) = String(TestPage.files.getValue(file))
}

private var questions = 0

/** Shows the document with this [id] in a frame that goes by this [name], once it is there. */
fun WebView.addView(
    id: String,
    sandbox: String? = "allow-scripts",
    name: String = id,
) {
    says("addView('$name', '$id', ${sandbox?.let { "'$it'" }})")
    until("views['$name'].isThere === true")
}

/** Shows a frame within the one that goes by this [name], and gives the path to it. */
fun WebView.addWithin(
    name: String,
    sandbox: String? = "allow-scripts",
): String {
    check(saysIn(name, "addWithin('inner', ${sandbox?.let { "'$it'" }})") == "there")
    return "$name/inner"
}

/**
 * Shows the document with this [id] in a frame anew, and has it take that frame to [address], which
 * only a policy of the page's could keep it from. It says nothing of what came of that.
 */
fun WebView.takesItsFrame(
    id: String,
    address: String,
) {
    addView(id)
    says("views['$id'].isThere = false")
    asksIn(id, "location.assign('$address')")
}

/** Has the frame at [path] run [code], and does not wait for what comes of it. Gives its number. */
fun WebView.asksIn(
    path: String,
    code: String,
): Int {
    questions++
    says("askIn('$path', $questions, ${JSONObject.quote(code)})")
    return questions
}

/** What [code] comes to in the frame at [path], as text: a promise's value, or its error's name. */
fun WebView.saysIn(
    path: String,
    code: String,
): String {
    val number = asksIn(path, code)
    until("answers.has($number)")
    return says("answers.get($number)")
}

/**
 * Whether WebView goes by the flags of `phone/device-test.sh`, with which it finds a [SecureListener]
 * and asks no name server for anything. A phone that somebody uses reads none.
 */
fun namesLeadHere(): Boolean {
    val shell = InstrumentationRegistry.getInstrumentation().uiAutomation
    val file = "/data/local/tmp/webview-command-line"
    val flags =
        shell.executeShellCommand("cat $file").use { said ->
            FileInputStream(said.fileDescriptor).bufferedReader().readText()
        }
    return "MAP *.${SecureListener.NAME} 127.0.0.1" in flags
}
