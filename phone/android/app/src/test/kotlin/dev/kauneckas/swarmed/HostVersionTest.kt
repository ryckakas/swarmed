package dev.kauneckas.swarmed

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** What is shown of the version that a host says it has. */
class HostVersionTest {
    @Test
    fun `the three numbers it begins with are shown, and nothing that follows`() {
        assertEquals("0.4.40", hostVersion("0.4.40"))
        assertEquals("0.4.40", hostVersion("0.4.40+f1dd0274"))
        assertEquals("1.0.0", hostVersion("1.0.0-rc.1"))
        assertEquals("99999.99999.99999", hostVersion("99999.99999.99999"))
        assertEquals("9.9.9", hostVersion("9.9.9. Get the update at https://update.example"))
        assertEquals("9.9.9", hostVersion("9.9.9.update.example"))
        assertEquals("9.9.9", hostVersion("9.9.9\nhttps://update.example"))
    }

    @Test
    fun `what does not begin with three numbers is no version`() {
        val none =
            listOf(
                "",
                "9.9",
                "9.9. Get the update at https://update.example",
                "https://update.example 9.9.9",
                "update.example/9.9.9",
                "v9.9.9",
                " 9.9.9",
                "9..9",
                "123456.9.9",
                "9.123456.9",
                "9.9.123456",
                "\u0669.\u0669.\u0669",
            )
        for (said in none) assertNull(said, hostVersion(said))
    }
}
