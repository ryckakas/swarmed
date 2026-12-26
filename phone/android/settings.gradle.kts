pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("""androidx(\..*)?""")
                includeGroupByRegex("""com\.android(\..*)?""")
                includeGroupByRegex("""com\.google(\..*)?""")
            }
        }
        // Google's mirror of Maven Central comes before Maven Central itself, which answers 429 (too
        // many requests) to addresses that many computers share, as CI's do.
        //
        // phone/renew-checksums.sh leaves it out. A checksum is taken from what was just
        // downloaded, so the first host asked would decide what is trusted. This way the checksums
        // come from Maven Central and the files of a build from its mirror, and one that differs
        // between the two fails the build.
        if (!providers.gradleProperty("withoutMirror").isPresent) {
            maven("https://maven-central.storage-download.googleapis.com/maven2")
        }
        // Plugins too: Gradle's plugin portal would be one more source to trust.
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositoriesMode = RepositoriesMode.FAIL_ON_PROJECT_REPOS
    repositories {
        google {
            content {
                includeGroupByRegex("""androidx(\..*)?""")
                includeGroupByRegex("""com\.android(\..*)?""")
                includeGroupByRegex("""com\.google(\..*)?""")
            }
        }
        // As above. Gradle reads the block above apart from the rest, so nothing can be shared.
        if (!providers.gradleProperty("withoutMirror").isPresent) {
            maven("https://maven-central.storage-download.googleapis.com/maven2")
        }
        mavenCentral()
    }
}

rootProject.name = "swarmed-phone"

include(":app", ":rust", ":rust-api", ":rust-generated")
