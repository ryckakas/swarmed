pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("""androidx(\..*)?""")
                includeGroupByRegex("""com\.android(\..*)?""")
                includeGroupByRegex("""com\.google(\..*)?""")
            }
        }
        // Plugins too: Gradle's plugin portal would be a third source to trust.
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
        mavenCentral()
    }
}

rootProject.name = "swarmed-phone"

include(":app")
