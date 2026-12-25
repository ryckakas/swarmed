buildscript {
    dependencies {
        // The Android plugin compiles Kotlin itself, with the older version it brings along unless a
        // newer one is on this classpath.
        classpath(libs.kotlin.gradle.plugin)
    }
}

plugins {
    // For `check`, so that ktlint runs with everything else.
    base
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.compose.compiler) apply false
    alias(libs.plugins.detekt) apply false
}

val ktlint =
    configurations.create("ktlint") {
        isCanBeConsumed = false
    }

dependencies {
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
        exclude("**/build/**", "**/.gradle/**", "**/.kotlin/**")
    }

fun JavaExec.runKtlint(vararg options: String) {
    classpath = ktlint
    mainClass = "com.pinterest.ktlint.Main"
    args(
        *options,
        "--relative",
        "**/*.kt",
        "**/*.kts",
        "!**/build/**",
        "!**/.gradle/**",
        "!**/.kotlin/**",
    )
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
