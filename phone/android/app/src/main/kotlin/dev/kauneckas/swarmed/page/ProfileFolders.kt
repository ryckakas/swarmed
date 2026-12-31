package dev.kauneckas.swarmed.page

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS

/**
 * The folders that WebView has on the phone for its profiles, and its list of which profile has which.
 * It asks WebView nothing.
 *
 * **What it deletes is narrow:** only what is a folder itself, lies directly in one of the two places and
 * is named as WebView names those of profiles, which `Default` is not. Of a link in one of them the link
 * alone goes ([deleteAll]).
 */
internal class ProfileFolders(
    /** Where WebView has what pages keep, and its list. */
    private val data: File,
    /** Where it has their cache. */
    private val cache: File,
) {
    /**
     * Deletes the folder of every profile but of those with these [names], which are all that WebView
     * knows.
     *
     * It throws if it cannot tell which folders these have, and has deleted nothing then: a folder too
     * many would be that of a host's page. It throws too if one stays that was to go. Only the kind of
     * what it throws may be told, since the words can have a name or a path.
     */
    fun keepOnly(names: Set<String>) {
        val theirs = foldersOf(names)
        val nobodys = (foldersIn(data) + foldersIn(cache)).filter { it.name !in theirs }
        nobodys.forEach(::deleteAll)
        if (nobodys.any(File::exists)) throw IOException("a folder stays")
    }

    /**
     * By WebView's list, which has to name exactly these: any other is not the one that it goes by. That
     * holds for no names as well, since an answer that lacks some would else cost paired hosts theirs.
     */
    private fun foldersOf(names: Set<String>): Set<String> {
        val list = listed()
        val folders =
            List(list.length(), list::getJSONObject)
                .associate { it.getString("name") to it.getString("path") }
        check(folders.keys == names && folders.size == list.length()) { "it names others" }
        check(folders.values.all(NAMED::matches)) { "it names the folders in another way" }
        return folders.values.toSet()
    }

    /** Only what is not there names none: WebView may not have written it yet. */
    private fun listed(): JSONArray =
        File(data, LIST)
            .takeIf(File::exists)
            ?.let { JSONObject(it.readText()) }
            ?.ifThere("profile", JSONObject::getJSONObject)
            ?.ifThere("list", JSONObject::getJSONArray)
            ?: JSONArray()

    /** What [gets] gives of this [name], and it throws if that has another form. */
    private fun <T> JSONObject.ifThere(
        name: String,
        gets: JSONObject.(String) -> T,
    ): T? = if (has(name)) gets(name) else null

    private fun foldersIn(place: File): List<File> {
        if (!place.exists()) return emptyList()
        val all = place.listFiles() ?: throw IOException("it cannot be listed")
        return all.filter {
            NAMED.matches(it.name) && Files.isDirectory(it.toPath(), NOFOLLOW_LINKS)
        }
    }

    private companion object {
        const val LIST = "pref_store"
        val NAMED = Regex("Profile [0-9]+")
    }
}
