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
    // Newer than the target because this Compose compiles against nothing older. What Android
    // changes for an app follows the target, so nothing of 17 is switched on.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    buildToolsVersion = "36.0.0"

    defaultConfig {
        // Never changes: under another one Android sees another app, and the pairings are lost.
        applicationId = "dev.kauneckas.swarmed"
        minSdk = 29
        targetSdk = 36
    }

    buildTypes {
        // The test build, signed with the debug key of the computer that builds. Its own ID puts it
        // beside the real app, which it can never replace.
        debug {
            applicationIdSuffix = ".dev"
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    testOptions {
        unitTests.isIncludeAndroidResources = true
    }
}

androidComponents {
    // Here rather than in defaultConfig, which would read git before every build and set the
    // project up anew after each commit.
    onVariants { variant ->
        variant.outputs.forEach { output ->
            output.versionName = versionName()
            output.versionCode = versionCode()
        }
    }
}

val robolectricAndroid =
    configurations.create("robolectricAndroid") {
        isCanBeConsumed = false
        isTransitive = false
    }

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.activity.compose)
    implementation(libs.compose.material3)

    testImplementation(platform(libs.compose.bom))
    testImplementation(libs.compose.ui.test.junit4)
    testImplementation(libs.junit)
    testImplementation(libs.robolectric)

    robolectricAndroid(libs.robolectric.android)
}

// Robolectric would download the Android it runs the tests on by itself, past Gradle and its
// checksums. Given a folder, it downloads nothing and fails if its Android is not in there.
val robolectricFolder =
    tasks.register<Sync>("robolectricFolder") {
        from(robolectricAndroid)
        into(layout.buildDirectory.dir("robolectric"))
    }

tasks.withType<Test>().configureEach {
    inputs.files(robolectricFolder).withPathSensitivity(PathSensitivity.RELATIVE)
    systemProperty(
        "robolectric.dependency.dir",
        layout.buildDirectory
            .dir("robolectric")
            .get()
            .asFile.path,
    )
}
