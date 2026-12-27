package dev.kauneckas.swarmed

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge

/**
 * Draws what [SwarmedApp] has, and has nothing itself.
 *
 * **It never looks at the intent that opened it.** Any app may open it, with whatever address and
 * extras it likes, so nothing in there may lead to a pairing or anywhere else.
 */
class MainActivity : ComponentActivity() {
    private val app get() = application as SwarmedApp

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            SwarmedTheme { Screens(app) }
        }
    }

    override fun onStart() {
        super.onStart()
        app.screensInFront(1)
    }

    override fun onStop() {
        super.onStop()
        app.screensInFront(-1)
    }
}
