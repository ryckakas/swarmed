package dev.kauneckas.swarmed

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val version = packageManager.getPackageInfo(packageName, 0).versionName.orEmpty()
        val app = application as SwarmedApp
        setContent {
            val rust by app.rust.collectAsState()
            SwarmedTheme {
                NoHostScreen(appVersion = version, rust = rust)
            }
        }
    }
}
