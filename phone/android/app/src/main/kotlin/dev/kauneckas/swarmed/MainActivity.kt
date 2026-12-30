package dev.kauneckas.swarmed

import android.content.res.Configuration
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge

/**
 * Draws what [SwarmedApp] has, and has nothing itself.
 *
 * **It never looks at the intent that opened it,** nor at one that comes while it is open. Any app
 * may open it, with whatever address and extras it likes, so nothing in there may lead to a pairing
 * or anywhere else.
 */
class MainActivity : ComponentActivity() {
    private val app get() = application as SwarmedApp

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        staysOnBack()
        setContent {
            SwarmedTheme { Screens(app) }
        }
    }

    /**
     * The manifest has these changes come here, where Android would else make the activity anew and
     * with it the host's page, and lose what was typed there. What Compose draws follows by itself.
     */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        // Light or dark: the signs in the system's bars, and what is behind all that is drawn.
        enableEdgeToEdge()
        window.setBackgroundDrawableResource(R.color.dusk)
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
