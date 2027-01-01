package dev.kauneckas.swarmed.page

import android.content.ActivityNotFoundException
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.webkit.ConsoleMessage
import android.webkit.GeolocationPermissions
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import dev.kauneckas.swarmed.R

/** Answers whatever the page and all that is in it ask for, and says where it may go. */
internal class PageClient(
    private val loads: PageLoads,
    private val links: LinksOut,
    private val photos: PhotoChooser,
    private val way: WayOut,
    /** This WebView is of no use any more: see [HostView.gone]. */
    private val gone: () -> Unit,
) : WebViewClient() {
    /**
     * **Null has WebView ask the network itself,** and is given for one thing alone: an origin that an
     * MCP app in the page may reach, by a frame's request and never as a page. It runs on WebView's
     * threads and may wait here for a file, a document or an image. What it gives never waits: a few
     * answers that did would hold up all others for good.
     */
    override fun shouldInterceptRequest(
        view: WebView,
        request: WebResourceRequest,
    ): WebResourceResponse? {
        val address = request.url.toString()
        val isPage = request.isForMainFrame
        return when (val door = doorFor(address, request.method)) {
            is Door.File -> {
                file(door.path, isPage) ?: refused()
            }

            is Door.Shared -> {
                (if (isPage) null else loads.shared(door.word))?.let(::given)
                    ?: refused()
            }

            is Door.View -> {
                (if (isPage) null else document(door.path)) ?: refused(isView = true)
            }

            is Door.Shut -> {
                refused(door.isViews)
            }

            is Door.Out -> {
                if (!isPage && way.leadsTo(address)) null else refused()
            }
        }
    }

    private fun file(
        path: String,
        isPage: Boolean,
    ): WebResourceResponse? {
        val file =
            when {
                isPage && path == "/" -> loads.root().also { way.begins(loads.begun.value) }

                // None of the other files is a page.
                isPage -> null

                else -> loads.file(path)
            }
        return file?.let(::given)
    }

    /** An MCP app gets into its frame only once it reaches what it declared. */
    private fun document(path: String): WebResourceResponse? {
        val load = loads.begun.value
        return loads.view(path)?.let { document ->
            if (way.opens(document.reaches, load)) {
                given(document)
            } else {
                document.close()
                loads.lacks(path)
                null
            }
        }
    }

    /** True has the page stay as it is. */
    override fun shouldOverrideUrlLoading(
        view: WebView,
        request: WebResourceRequest,
    ): Boolean =
        !request.isForMainFrame ||
            !links.follow(request.url.toString(), touched = request.hasGesture())

    /**
     * Of a new load alone, never of a frame. The page before it waits for nothing any more. If it still
     * waited for photos, this WebView would never have any chosen again: see [PhotoChooser].
     */
    override fun onPageStarted(
        view: WebView,
        address: String?,
        icon: Bitmap?,
    ) {
        if (photos.pageGoes()) gone()
    }

    /** Without true the app would end with it. */
    override fun onRenderProcessGone(
        view: WebView,
        detail: RenderProcessGoneDetail?,
    ): Boolean {
        gone()
        return true
    }
}

/** Has another app open what a link of the page's leads to, or tells the user that none does. */
internal class LinksOut(
    private val screen: Context,
    /** Whether the user sees the page. One that they do not see leads them nowhere. */
    private val isSeen: () -> Boolean,
) {
    /** Always the same one, so that a page that presses many links has it shown once. */
    private val line by lazy {
        Toast.makeText(screen, R.string.link_not_opened, Toast.LENGTH_SHORT)
    }

    /**
     * Follows a link to [address], or a page that goes there by itself. True if the page is to load
     * itself again. Else it stays as it is, wherever the link led.
     */
    fun follow(
        address: String,
        touched: Boolean,
    ): Boolean {
        val isMeant = touched && isSeen()
        val leads = leads(address, isMeant)
        val opened = leads is Leads.Out && opens(leads.link)
        if (isMeant && !opened && leads != Leads.Reloads) line.show()
        return leads == Leads.Reloads
    }

    private fun opens(link: OutwardLink): Boolean =
        try {
            screen.startActivity(link.intent())
            true
        } catch (_: ActivityNotFoundException) {
            false
        } catch (_: SecurityException) {
            // The app that would take it lets no other open it.
            false
        }
}

/**
 * Refuses all that a page could ask of the phone but [photos], and keeps what it prints out of
 * Android's log.
 *
 * **A page has no dialog of the system's.** It would have the page's words in it, and one that comes
 * again and again would hold the user in the app.
 */
internal class RefusesAll(
    private val photos: PhotoChooser,
    /** What a field takes that accepts all this, or nothing if it may be a frame's. */
    private val takes: (List<String>) -> List<String>,
) : WebChromeClient() {
    override fun onPermissionRequest(request: PermissionRequest) = request.deny()

    override fun onGeolocationPermissionsShowPrompt(
        origin: String,
        callback: GeolocationPermissions.Callback,
    ) = callback.invoke(origin, false, false)

    /** Each one is answered at once that is not the page's, or the next one would wait behind it. */
    override fun onShowFileChooser(
        view: WebView,
        chosen: ValueCallback<Array<Uri>>,
        params: FileChooserParams,
    ): Boolean {
        val accepts = takes(params.acceptTypes.orEmpty().toList())
        val wanted = photosWanted(params.mode, accepts, params.isCaptureEnabled, params.writes())
        photos.asks(wanted, chosen)
        return true
    }

    /** No older Android tells it. */
    private fun FileChooserParams.writes(): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.CINNAMON_BUN &&
            permissionMode == FileChooserParams.PERMISSION_MODE_READ_WRITE

    override fun onConsoleMessage(message: ConsoleMessage): Boolean = true

    override fun onJsAlert(
        view: WebView,
        address: String?,
        words: String?,
        answer: JsResult,
    ): Boolean = cancels(answer)

    override fun onJsConfirm(
        view: WebView,
        address: String?,
        words: String?,
        answer: JsResult,
    ): Boolean = cancels(answer)

    override fun onJsPrompt(
        view: WebView,
        address: String?,
        words: String?,
        filledIn: String?,
        answer: JsPromptResult,
    ): Boolean = cancels(answer)

    /** Asked whether a page may go that would rather stay. It may. */
    override fun onJsBeforeUnload(
        view: WebView,
        address: String?,
        words: String?,
        answer: JsResult,
    ): Boolean {
        answer.confirm()
        return true
    }

    private fun cancels(answer: JsResult): Boolean {
        answer.cancel()
        return true
    }
}
