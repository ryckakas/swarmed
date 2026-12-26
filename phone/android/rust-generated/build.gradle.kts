// The Kotlin code that UniFFI writes to call Rust, compiled apart from ours: the root build holds
// it to no bar. It is made anew by each build, by the tasks in rust/build.gradle.kts.

plugins {
    id("org.jetbrains.kotlin.jvm")
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
        // Nobody can act on them, and they would hide those that somebody can.
        suppressWarnings = true
    }
}

val written =
    configurations.create("written") {
        isCanBeConsumed = false
    }

kotlin.sourceSets.main {
    kotlin.srcDir(written)
}

dependencies {
    written(project(path = ":rust", configuration = "writtenKotlin"))

    // Only to compile: for Android it is another file, which has the library for a phone in it.
    compileOnly(libs.jna)
    implementation(libs.coroutines.core)
}
