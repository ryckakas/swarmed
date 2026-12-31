plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose.compiler)
}

val repository = rootProject.layout.projectDirectory.dir("../..")

/** The three numbers of Swarmed's version, from the one place it is kept: the root Cargo.toml. */
val swarmedVersion: Provider<List<String>> =
    providers.fileContents(repository.file("Cargo.toml")).asText.map { cargo ->
        val section = cargo.substringAfter("\n[workspace.package]\n", "").substringBefore("\n[")
        val version = Regex("""(?m)^version = "(\d+)\.(\d+)\.(\d+)"$""").find(section)
        version?.groupValues?.drop(1)
            ?: throw GradleException("No version X.Y.Z under [workspace.package] in Cargo.toml.")
    }

/** What git answers. It fails with git's own words, since guessing would call any build a release. */
fun git(vararg arguments: String): Provider<String> {
    val run =
        providers.exec {
            commandLine("git", "-C", repository.asFile.path, *arguments)
            isIgnoreExitValue = true
        }
    val said = run.standardError.asText
    return run.result.zip(run.standardOutput.asText) { result, answer ->
        if (result.exitValue != 0) {
            throw GradleException("No version for the app, as git failed: ${said.get().trim()}")
        }
        answer.trim()
    }
}

/** The version alone for a release, and with the commit for every build between two of them. */
fun versionName(): Provider<String> {
    val version = swarmedVersion.map { it.joinToString(".") }
    // An unpacked source archive has no commit to name.
    if (!repository.file(".git").asFile.exists()) return version
    val tags = git("tag", "--points-at", "HEAD")
    val commit = git("rev-parse", "--short", "HEAD")
    return version.map { if ("v$it" in tags.get().lines()) it else "$it+${commit.get()}" }
}

/** Grows with each version, as Android asks: 0.4.40 is 4040, 1.2.3 is 1002003. */
fun versionCode(): Provider<Int> =
    swarmedVersion.map { numbers ->
        numbers.fold(0) { code, number ->
            if (number.length > 3) {
                throw GradleException(
                    "Version ${numbers.joinToString(".")} has a number of 1000 or more, which the" +
                        " phone app's version code has no room for.",
                )
            }
            code * 1_000 + number.toInt()
        }
    }

android {
    namespace = "dev.kauneckas.swarmed"

    defaultConfig {
        // Never changes: under another one Android sees another app, and the pairings are lost.
        applicationId = "dev.kauneckas.swarmed"
        targetSdk = 36
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        // The processors the Rust library is built for. JNA brings its own for more of them, on which
        // the app would install and then not find ours.
        ndk {
            abiFilters += setOf("arm64-v8a", "x86_64")
        }
    }

    buildTypes {
        // The test build, signed with the debug key of the computer that builds. Its own ID puts it
        // beside the real app, which it can never replace.
        debug {
            applicationIdSuffix = ".dev"
        }
    }

    buildFeatures {
        compose = true
    }

    // JNA's for a processor that Android no longer runs on. The build would say that it cannot take
    // the names of the functions out of them, though the APK leaves them out anyway.
    packaging {
        jniLibs.excludes += "lib/mips*/**"
    }

    testOptions {
        unitTests.isIncludeAndroidResources = true
    }

    // What the tests here and those on a device both use.
    sourceSets {
        for (tests in listOf("test", "androidTest")) {
            named(tests) { kotlin.directories += "src/bothTests/kotlin" }
        }
    }
}

/** Takes [files] from the rest of the repository to the tests on a device. */
abstract class TakesAlong : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.NAME_ONLY)
    abstract val files: ConfigurableFileCollection

    @get:OutputDirectory
    abstract val assets: DirectoryProperty

    @get:Inject
    abstract val system: FileSystemOperations

    @TaskAction
    fun takes() {
        system.sync {
            from(files)
            into(assets)
        }
    }
}

// The very document by which a page finds out what WebView heeds, as a host hands it out: what is tried
// there is what a host's page goes by. And the pushes as a host sends them.
val takesAlong =
    tasks.register<TakesAlong>("takesAlong") {
        files.from(repository.file("crates/core/src/views/check.html"))
        files.from(
            fileTree(repository.dir("crates/protocol/recorded/1/push")) {
                include("host-push-*.json")
            },
        )
    }

androidComponents {
    onVariants { variant ->
        val tests = variant.androidTest?.sources?.assets
        tests?.addGeneratedSourceDirectory(takesAlong, TakesAlong::assets)
    }

    // Here rather than in defaultConfig, which would read git before every build and set the
    // project up anew after each commit.
    onVariants { variant ->
        variant.outputs.forEach { output ->
            output.versionName = versionName()
            output.versionCode = versionCode()
        }
    }
}

// What the page and the app say to each other is recorded there for both, beside it are the cases that
// the host and the app are both held to, and the tests read them. Gradle would not see one change, and
// take the tests for done.
tasks.withType<Test>().configureEach {
    for ((name, folder) in mapOf("recordedMessages" to "recorded", "sharedCases" to "cases")) {
        inputs
            .dir(repository.dir("crates/protocol/$folder"))
            .withPropertyName(name)
            .withPathSensitivity(PathSensitivity.RELATIVE)
    }
}

dependencies {
    implementation(project(":rust-api"))
    // Found as the app runs, and seen by no code of the app's: so its Kotlin compiles without Rust.
    runtimeOnly(project(":rust"))

    implementation(platform(libs.compose.bom))
    implementation(libs.activity.compose)
    implementation(libs.code.scanner)
    implementation(libs.compose.material3)
    implementation(libs.coroutines.core)
    implementation(libs.unifiedpush.connector)
    implementation(libs.webkit)
    // The connector reaches it by Android's broadcasts, and no code of the app's does.
    runtimeOnly(libs.unifiedpush.embedded.fcm)

    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.compose.ui.test.junit4)
    testImplementation(libs.coroutines.test)
    testImplementation(libs.junit)
    testImplementation(libs.robolectric)

    // Seen by the tests on a device alone, for what only Rust's own test calls can show there. All of
    // it is in the app's APK already.
    androidTestImplementation(project(":rust"))
    androidTestImplementation(project(":rust-generated"))
    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.androidx.test.junit)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.compose.ui.test.junit4)
    androidTestImplementation(libs.coroutines.core)
}
