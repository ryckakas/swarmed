import com.android.build.api.dsl.CommonExtension
import com.android.build.api.dsl.Lint
import dev.detekt.gradle.extensions.DetektExtension
import org.jetbrains.kotlin.gradle.tasks.KotlinCompilationTask

buildscript {
    dependencies {
        // The Android plugin compiles Kotlin itself, with the older version it brings along unless a
        // newer one is on this classpath.
        classpath(libs.kotlin.gradle.plugin)
    }
}

plugins {
    // For `check`, so that ktlint and the build scripts' detekt run with everything else.
    base
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.android.library) apply false
    alias(libs.plugins.compose.compiler) apply false
    alias(libs.plugins.detekt)
}

// What is Gradle's and not ours. The build folders by their own paths, since a package of the app
// may be called build as well.
val notOurs =
    allprojects.map { "${it.layout.buildDirectory.get().asFile.relativeTo(rootDir)}/**" } +
        listOf(".gradle/**", ".kotlin/**")

// What UniFFI writes at each build, and nothing else. Nobody can mend a finding there, so such a
// module is held to no bar, and may hold no code of ours.
val onlyGenerated = setOf(":rust-generated")

/** The Android that every module is built with, and the oldest it runs on. */
fun CommonExtension.useOneAndroid() {
    // Newer than the app's target because this Compose compiles against nothing older. What Android
    // changes for an app follows the target, so nothing of 17 is switched on.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    // phone/sdk.sh reads the next two, so that the scripts use the tools that the build uses.
    buildToolsVersion = "36.0.0"
    ndkVersion = "30.0.16248370"
    defaultConfig.minSdk = 29
    compileOptions.sourceCompatibility = JavaVersion.VERSION_17
    compileOptions.targetCompatibility = JavaVersion.VERSION_17
}

// The bar stands here for every module, those added later included: a module does not repeat it,
// and so cannot forget it.

fun DetektExtension.holdToTheBar() {
    buildUponDefaultConfig = true
    config.setFrom(rootProject.file("config/detekt.yml"))
}

fun Lint.holdToTheBar() {
    abortOnError = true
    warningsAsErrors = true
    checkTestSources = true
    // They speak up on the day somebody else publishes a release, and so would fail a build in
    // which nothing changed. Dependabot moves the versions, and the target moves by hand.
    disable +=
        setOf(
            "AndroidGradlePluginVersion",
            "GradleDependency",
            "NewerVersionAvailable",
            "OldTargetApi",
        )
}

fun Project.holdToTheBar() {
    pluginManager.apply("dev.detekt")
    extensions.configure<DetektExtension> { holdToTheBar() }
    // These two read the code with its types, which some rules need. The task named detekt reads
    // the same files without them.
    tasks.named("check") { dependsOn("detektMain", "detektTest") }
    tasks.named("detekt") { enabled = false }

    tasks.withType<KotlinCompilationTask<*>>().configureEach {
        compilerOptions.allWarningsAsErrors = true
    }
}

// Robolectric would download the Android it runs the tests on by itself, past Gradle and its
// checksums. Given a folder, it downloads nothing and fails if its Android is not in there.
val robolectricAndroid =
    configurations.create("robolectricAndroid") {
        isCanBeConsumed = false
        isTransitive = false
    }

val robolectricFolder =
    tasks.register<Sync>("robolectricFolder") {
        from(robolectricAndroid)
        into(layout.buildDirectory.dir("robolectric"))
    }

fun Test.runOnRobolectricsOwnAndroid() {
    inputs.files(robolectricFolder).withPathSensitivity(PathSensitivity.RELATIVE)
    val folder = rootProject.layout.buildDirectory.dir("robolectric")
    systemProperty("robolectric.dependency.dir", folder.get().asFile.path)
}

detekt {
    holdToTheBar()
    source.setFrom(
        fileTree(rootDir) {
            include("**/*.gradle.kts")
            exclude(notOurs)
        },
    )
}

subprojects {
    listOf("com.android.application", "com.android.library").forEach { android ->
        pluginManager.withPlugin(android) {
            holdToTheBar()
            extensions.getByType<CommonExtension>().useOneAndroid()
            extensions.getByType<CommonExtension>().lint.holdToTheBar()
            tasks.withType<Test>().configureEach { runOnRobolectricsOwnAndroid() }
        }
    }
    val generated = path in onlyGenerated
    pluginManager.withPlugin("org.jetbrains.kotlin.jvm") {
        if (!generated) {
            holdToTheBar()
            // Android's lint for a module without Android in it.
            pluginManager.apply("com.android.lint")
            extensions.configure<Lint> { holdToTheBar() }
        }
    }
    afterEvaluate {
        if (generated && file("src").exists()) {
            throw GradleException(
                "$path is for generated code alone, which is held to no bar, and it has a folder" +
                    " src: put that code into another module.",
            )
        }
        if (!generated && buildFile.exists() && !pluginManager.hasPlugin("dev.detekt")) {
            throw GradleException(
                "$path is a kind of module that the root build.gradle.kts does not hold to the" +
                    " bar yet: add its plugin there.",
            )
        }
    }
}

val ktlint =
    configurations.create("ktlint") {
        isCanBeConsumed = false
    }

dependencies {
    robolectricAndroid(libs.robolectric.android)
    ktlint(libs.ktlint.cli) {
        attributes {
            attribute(Bundling.BUNDLING_ATTRIBUTE, objects.named(Bundling.EXTERNAL))
        }
    }
}

// Over the whole project from here, so that a module added later is covered without a word in it.
val kotlinFiles =
    fileTree(projectDir) {
        include("**/*.kt", "**/*.kts")
        exclude(notOurs)
    }

fun JavaExec.runKtlint(vararg options: String) {
    classpath = ktlint
    mainClass = "com.pinterest.ktlint.Main"
    args(*options, "--relative")
    // Each file by its name. By a pattern ktlint would look for them itself, in the build folders
    // too, and break off when another task deletes a file there at that moment.
    val files: FileCollection = kotlinFiles
    argumentProviders.add(CommandLineArgumentProvider { files.map(File::getPath) })
}

val ktlintCheck =
    tasks.register<JavaExec>("ktlintCheck") {
        group = LifecycleBasePlugin.VERIFICATION_GROUP
        description = "Checks the formatting of all Kotlin code, the build scripts included."
        val report = layout.buildDirectory.file("reports/ktlint.txt")
        inputs.files(kotlinFiles, ".editorconfig").withPathSensitivity(PathSensitivity.RELATIVE)
        outputs.file(report)
        runKtlint("--reporter=plain", "--reporter=plain,output=${report.get().asFile}")
    }

tasks.check {
    dependsOn(ktlintCheck)
}

tasks.register<JavaExec>("ktlintFormat") {
    group = LifecycleBasePlugin.VERIFICATION_GROUP
    description = "Formats all Kotlin code, the build scripts included."
    runKtlint("--format")
}

// aapt2 is another file on each platform, and a build asks only for its own. The checksums have to
// hold on all of them, whichever renewed them, so phone/renew-checksums.sh asks for every one.
val aapt2ForEveryPlatform =
    configurations.create("aapt2ForEveryPlatform") {
        isCanBeConsumed = false
        isTransitive = false
        withDependencies {
            // Released together with aapt2 and under its version, which the Android plugin names
            // nowhere else that a build script can read.
            val version =
                buildscript.configurations["classpath"]
                    .incoming.resolutionResult.allComponents
                    .mapNotNull { it.moduleVersion }
                    .single { it.group == "com.android.tools.build" && it.name == "aapt2-proto" }
                    .version
            listOf("linux", "linux_arm64", "osx").forEach { platform ->
                add(project.dependencies.create("com.android.tools.build:aapt2:$version:$platform"))
            }
        }
    }

tasks.register<Sync>("aapt2ForEveryPlatform") {
    description = "Downloads aapt2 for every platform, for the checksums."
    from(aapt2ForEveryPlatform)
    into(layout.buildDirectory.dir("aapt2"))
}
