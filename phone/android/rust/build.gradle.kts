import java.util.Properties
import javax.inject.Inject

plugins {
    alias(libs.plugins.android.library)
}

// The Rust side of the app: crates/phone-ffi as a library, and the Kotlin code around it.
//
// Nothing here hangs on preBuild. Each task runs for what needs its files, so that a build that only
// compiles the app's Kotlin runs no cargo.

/** Lets one cargo run at a time: a second would wait for the first without saying so. */
abstract class OneCargo : BuildService<BuildServiceParameters.None>

/** Runs cargo, each time it is asked for: cargo knows what is up to date, and Gradle does not. */
abstract class Cargo : DefaultTask() {
    init {
        // Not by the annotation for it, which a task does not inherit.
        doNotTrackState("only cargo knows whether something changed")
    }

    /** Whether the build was told to do without Rust. */
    @get:Internal
    abstract val withoutRust: Property<Boolean>

    /** What phone/android/local.properties says, if there is one. */
    @get:Internal
    abstract val localProperties: Property<String>

    @get:Internal
    abstract val searchPath: Property<String>

    @get:Internal
    abstract val cargoHome: Property<String>

    @get:Internal
    abstract val home: Property<String>

    @get:Internal
    abstract val repository: DirectoryProperty

    @get:Inject
    protected abstract val processes: ExecOperations

    @get:Inject
    protected abstract val files: FileSystemOperations

    /** Where cargo builds. Said each time, since the environment can name another place. */
    @get:Internal
    protected val target: File get() = repository.get().dir("target").asFile

    protected fun cargo(
        command: String,
        vararg arguments: String,
        environment: Map<String, String> = emptyMap(),
    ) {
        if (withoutRust.get()) {
            throw GradleException(
                "This build was told to do without Rust, by -PwithoutRust, and $path needs it.",
            )
        }
        val cargo = findCargo()
        // cargo looks there for rustc, and for this computer's linker.
        val places = listOf(cargo.parent, searchPath.orNull, "/usr/bin", "/bin")
        processes.exec {
            workingDir = repository.get().asFile
            commandLine(cargo.path, command, "--locked", "--target-dir", target.path, *arguments)
            environment(environment)
            environment("PATH", places.filterNotNull().joinToString(":"))
        }
    }

    /** Also where Homebrew and rustup put it: Android Studio is often started without a PATH. */
    private fun findCargo(): File {
        val told = Properties()
        told.load(localProperties.getOrElse("").reader())
        val named = told.getProperty("cargo.dir")
        val usual =
            searchPath.getOrElse("").split(":") +
                listOfNotNull(cargoHome.orNull?.let { "$it/bin" }) +
                "${home.get()}/.cargo/bin" +
                listOf("/opt/homebrew/opt/rustup/bin", "/usr/local/opt/rustup/bin")
        val places = if (named != null) listOf(named) else usual.filter { it.isNotEmpty() }
        return places.map { File(it, "cargo") }.firstOrNull { it.canExecute() }
            ?: throw GradleException(
                "The app has Rust in it, and there is no cargo in ${places.joinToString()}." +
                    " Install Rust with rustup, or name the folder that cargo is in, as" +
                    " cargo.dir in phone/android/local.properties.",
            )
    }
}

/**
 * Builds the library for this computer, and has UniFFI write the Kotlin code that calls it.
 *
 * Never with the release profile, which takes out of the library what UniFFI reads in it. The tests
 * that need no device call this library too.
 */
abstract class CargoForThisComputer : Cargo() {
    @get:OutputDirectory
    abstract val library: DirectoryProperty

    @get:OutputDirectory
    abstract val kotlin: DirectoryProperty

    @TaskAction
    fun build() {
        val built = target.resolve("debug/${System.mapLibraryName("swarmed_phone_ffi")}")
        cargo("build", "-p", "swarmed-phone-ffi", "--lib")
        files.sync {
            from(built)
            into(library)
        }
        // By way of a folder that is empty before, since UniFFI leaves in it what it finds there.
        temporaryDir.deleteRecursively()
        val config = "crates/phone-ffi/uniffi.toml"
        cargo(
            "run",
            *arrayOf("-p", "swarmed-phone-bindgen", "--", "generate", "--no-format"),
            *arrayOf("--language", "kotlin", "--config", config),
            *arrayOf("--out-dir", temporaryDir.path, built.path),
        )
        files.sync {
            from(temporaryDir)
            into(kotlin)
        }
    }
}

/** Builds the library for the processors of phones and emulators. */
abstract class CargoForAndroid : Cargo() {
    /** Whether it is built as it ships, or fast and with what a debugger needs. */
    @get:Internal
    abstract val asItShips: Property<Boolean>

    /** The oldest Android that the app runs on: the library may ask for nothing newer. */
    @get:Internal
    abstract val oldestAndroid: Property<Int>

    @get:Internal
    abstract val ndk: DirectoryProperty

    @get:OutputDirectory
    abstract val libraries: DirectoryProperty

    @TaskAction
    fun build() {
        // Android's names of the processors, and Rust's.
        val processors =
            mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android")
        val profile = if (asItShips.get()) "release" else "dev"
        val targets = processors.values.flatMap { listOf("--target", it) }
        cargo(
            "build",
            *arrayOf("-p", "swarmed-phone-ffi", "--lib", "--profile", profile),
            *targets.toTypedArray(),
            environment =
                processors.values.flatMap(::tools).toMap() +
                    if (asItShips.get()) namesNoFolder() else emptyMap(),
        )
        val folder = if (asItShips.get()) "release" else "debug"
        files.sync {
            processors.forEach { (android, rust) ->
                from(target.resolve("$rust/$folder/libswarmed_phone_ffi.so")) { into(android) }
            }
            into(libraries)
        }
    }

    /**
     * Has the library name no folder of this computer. rustc writes the path of the source beside
     * each place that can panic, and the home folder in it says who built the app. A debugger needs
     * those paths, so this is for the library that ships alone.
     *
     * By the variable that cargo asks first: so none that somebody has set themselves replaces it,
     * and a folder may have a space in its name. Build scripts do not get it, as there is a target.
     */
    private fun namesNoFolder(): Map<String, String> {
        val home = home.get()
        // Where both fit, rustc takes the later one. The second may be outside of the first.
        val folders = listOf("$home=~", "${cargoHome.getOrElse("$home/.cargo")}=cargo")
        val flags = folders.map { "--remap-path-prefix=$it" }
        return mapOf("CARGO_ENCODED_RUSTFLAGS" to flags.joinToString("\u001f"))
    }

    /** The NDK's linker and C compiler, under the names by which cargo and the crates ask. */
    private fun tools(rust: String): List<Pair<String, String>> {
        val mac = System.getProperty("os.name").startsWith("Mac")
        val computer = if (mac) "darwin-x86_64" else "linux-x86_64"
        val programs = ndk.dir("toolchains/llvm/prebuilt/$computer/bin").get()
        val clang = programs.file("$rust${oldestAndroid.get()}-clang").asFile.path
        val name = rust.replace('-', '_')
        return listOf(
            "CARGO_TARGET_${name.uppercase()}_LINKER" to clang,
            "CC_$name" to clang,
            "AR_$name" to programs.file("llvm-ar").asFile.path,
        )
    }
}

val oneCargo =
    gradle.sharedServices.registerIfAbsent("oneCargo", OneCargo::class) {
        maxParallelUsages = 1
    }

tasks.withType<Cargo>().configureEach {
    usesService(oneCargo)
    val properties = rootProject.layout.projectDirectory.file("local.properties")
    withoutRust = providers.gradleProperty("withoutRust").isPresent
    localProperties = providers.fileContents(properties).asText
    searchPath = providers.environmentVariable("PATH")
    cargoHome = providers.environmentVariable("CARGO_HOME")
    home = providers.systemProperty("user.home")
    repository = rootProject.layout.projectDirectory.dir("../..")
}

val cargoForThisComputer =
    tasks.register<CargoForThisComputer>("cargoForThisComputer") {
        description = "Builds the Rust library for this computer, and the Kotlin code to call it."
        library = layout.buildDirectory.dir("rust/library")
        kotlin = layout.buildDirectory.dir("rust/kotlin")
    }

// The module :rust-generated compiles it, apart from the code here, which is held to the bar.
val writtenKotlin =
    configurations.create("writtenKotlin") {
        isCanBeResolved = false
    }

artifacts.add(writtenKotlin.name, cargoForThisComputer.flatMap { it.kotlin })

/** -PrustProfile=release puts the library as it ships into a test build too, as CI does. */
val shipsAlways =
    providers.gradleProperty("rustProfile").orNull?.let { profile ->
        if (profile != "release") {
            throw GradleException("-PrustProfile can only be release, and is \"$profile\".")
        }
        true
    } ?: false

android {
    namespace = "dev.kauneckas.swarmed.rust.library"

    testOptions {
        unitTests.isIncludeAndroidResources = true
    }
}

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar(Char::uppercase)
        val cargoForAndroid =
            tasks.register<CargoForAndroid>("cargoForAndroid$name") {
                description = "Builds the Rust library for phones and emulators."
                asItShips = shipsAlways || variant.buildType == "release"
                oldestAndroid = variant.minSdk.apiLevel
                ndk = sdkComponents.ndkDirectory
            }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(
            cargoForAndroid,
            CargoForAndroid::libraries,
        )
    }
}

dependencies {
    implementation(project(":rust-api"))
    implementation(project(":rust-generated"))
    implementation(libs.coroutines.core)
    // As Android's own kind of library, with JNA's part in C for a phone in it.
    implementation(variantOf(libs.jna) { artifactType("aar") })

    // And with its part for this computer.
    testRuntimeOnly(libs.jna)
    testImplementation(libs.coroutines.test)
    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
}

tasks.withType<Test>().configureEach {
    val library = cargoForThisComputer.flatMap { it.library }
    inputs.dir(library).withPathSensitivity(PathSensitivity.RELATIVE)
    val folder = layout.buildDirectory.dir("rust/library")
    systemProperty("jna.library.path", folder.get().asFile.path)
    // What a host sends as a push is recorded there, and a test reads it. Gradle would not see it
    // change, and take the tests for done.
    inputs
        .dir(rootProject.layout.projectDirectory.dir("../../crates/protocol/recorded/1/push"))
        .withPropertyName("recordedPushes")
        .withPathSensitivity(PathSensitivity.RELATIVE)
}
