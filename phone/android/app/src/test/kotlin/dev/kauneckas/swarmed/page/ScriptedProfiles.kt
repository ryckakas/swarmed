package dev.kauneckas.swarmed.page

import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * The profiles of WebView as one process of the app has them, over the folders that the next one finds.
 * It does as WebView 149 was seen to do:
 *
 * - **It knows those of the list that the last process has written,** and no others, whatever folders
 *   there are.
 * - **It counts the folders** from the number in that list on, and takes one that is there already.
 * - **It writes the list only when a test says so,** where WebView does ten seconds later, or as its
 *   window goes out of sight. A process that ends before that is simply not used any more.
 * - **It deletes none that was used in this process.**
 */
class ScriptedProfiles(
    private val data: File,
    private val cache: File,
) : OwnProfiles {
    private val list = File(data, LIST)
    private val folders = mutableMapOf<String, String>()
    private val used = mutableSetOf<String>()
    private var count = 0

    /** What it says of the names that it knows. */
    var answers: (Set<String>) -> Set<String>? = { it }

    init {
        val written = if (list.exists()) JSONObject(list.readText()) else JSONObject()
        written.optJSONObject("profile")?.let { profile ->
            count = profile.optInt("counter")
            val all = profile.optJSONArray("list") ?: JSONArray()
            for (at in 0 until all.length()) {
                val one = all.getJSONObject(at)
                folders[one.getString("name")] = one.getString("path")
            }
        }
    }

    fun writes() = write(list, folders.toList(), count)

    fun folderOf(name: String): String = folders.getValue(name)

    /** A page is opened in this one, which gives what an earlier one there has kept. */
    fun opens(name: String): String? {
        used += name
        val folder = folders.getOrPut(name) { "Profile ${++count}" }
        for (place in listOf(data, cache)) File(place, folder).mkdirs()
        return kept(name).takeIf { it.exists() }?.readText()
    }

    /** The page that is open in this one keeps [word]. */
    fun keeps(
        name: String,
        word: String,
    ) {
        val file = kept(name)
        file.parentFile?.mkdirs()
        file.writeText(word)
        File(cache, "${folderOf(name)}/$word").writeText(word)
    }

    private fun kept(name: String) = File(data, "${folderOf(name)}/Local Storage/kept")

    override fun names(): Set<String>? = answers(folders.keys.toSet())

    override fun delete(name: String): Boolean {
        check(name !in used) { "$name was used" }
        val folder = folders.remove(name) ?: return false
        for (place in listOf(data, cache)) File(place, folder).deleteRecursively()
        return true
    }

    override fun empty(name: String) {
        if (name in folders) {
            used += name
            kept(name).delete()
        }
    }

    companion object {
        private const val LIST = "pref_store"

        /** Has the [list] say this, as WebView writes it, beside what else is in there. */
        fun write(
            list: File,
            folders: List<Pair<String, String>>,
            count: Int,
        ) {
            val all =
                folders.map { (name, path) ->
                    JSONObject(mapOf("name" to name, "path" to path))
                }
            val profile = JSONObject().put("counter", count).put("list", JSONArray(all))
            list.writeText(JSONObject().put("profile", profile).put("other", 1).toString())
        }
    }
}
