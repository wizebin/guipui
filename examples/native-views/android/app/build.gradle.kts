import java.util.Properties

plugins {
    id("com.android.application")
}

android {
    namespace = "com.guipui.nativeviews"
    compileSdk = 37
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "com.guipui.nativeviews"
        minSdk = 28
        targetSdk = 36
        versionCode = 1
        versionName = "1.0"
        ndk { abiFilters += "arm64-v8a" }
    }

    // Reads keystore.properties, which isn't to be committed: storeFile, storePassword, keyAlias and keyPassword.
    val keys = rootProject.file("keystore.properties")
    if (keys.exists()) {
        val held = Properties().apply { keys.inputStream().use { load(it) } }
        signingConfigs.create("release") {
            storeFile = rootProject.file(held.getProperty("storeFile"))
            storePassword = held.getProperty("storePassword")
            keyAlias = held.getProperty("keyAlias")
            keyPassword = held.getProperty("keyPassword")
        }
    }

    buildTypes {
        // `cargo guipui run --release` may use the key this computer has for trying things out. A build never does.
        val trying = signingConfigs.getByName("debug").takeIf { project.hasProperty("forTrying") }
        release { signingConfig = signingConfigs.findByName("release") ?: trying }
    }
}

dependencies {
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.core:core:1.15.0")
    implementation("androidx.games:games-activity:4.4.0")
}

abstract class BuildRust : DefaultTask() {
    @get:Input abstract val profile: Property<String>
    @get:Input abstract val lowest: Property<Int>
    @get:Internal abstract val crate: DirectoryProperty
    @get:Internal abstract val ndk: DirectoryProperty
    @get:OutputDirectory abstract val made: DirectoryProperty
    @get:Inject abstract val running: ExecOperations
    @get:Inject abstract val files: FileSystemOperations

    @TaskAction
    fun build() {
        val target = "aarch64-linux-android"
        val tools = ndk.get().asFile.resolve("toolchains/llvm/prebuilt").listFiles()!!.first().resolve("bin")
        val clang = tools.resolve("$target${lowest.get()}-clang").path
        val home = System.getProperty("user.home")
        running.exec {
            workingDir = crate.get().asFile
            environment("PATH", "$home/.cargo/bin:${System.getenv("PATH")}")
            environment("CC_aarch64_linux_android", clang)
            environment("CXX_aarch64_linux_android", "$clang++")
            environment("AR_aarch64_linux_android", tools.resolve("llvm-ar").path)
            environment("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER", clang)
            commandLine(
                "cargo", "rustc", "--lib", "--crate-type", "cdylib", "--profile", profile.get(),
                "--target", target, "--target-dir", "target/phone",
            )
        }
        val folder = if (profile.get() == "dev") "debug" else profile.get()
        files.copy {
            from(crate.get().file("target/phone/$target/$folder/libnative_views.so"))
            into(made.get().dir("arm64-v8a"))
        }
    }
}

// Files that go along with it, which `guipui_window::shipped` finds.
abstract class Ship : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE) abstract val from: ConfigurableFileCollection
    @get:OutputDirectory abstract val made: DirectoryProperty
    @get:Inject abstract val files: FileSystemOperations

    @TaskAction
    fun ship() {
        files.sync {
            from(this@Ship.from)
            into(made.get().dir("shipped"))
        }
    }
}

androidComponents {
    onVariants { variant ->
        val task = tasks.register<BuildRust>("buildRust${variant.name.replaceFirstChar(Char::uppercase)}") {
            profile = if (variant.buildType == "release") "release" else "dev"
            lowest = 28
            crate = rootProject.layout.projectDirectory.dir("..")
            ndk = sdkComponents.ndkDirectory
            // Cargo knows what has changed.
            outputs.upToDateWhen { false }
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(task, BuildRust::made)
        val ship = tasks.register<Ship>("ship${variant.name.replaceFirstChar(Char::uppercase)}") {
            from.from(fileTree(rootProject.layout.projectDirectory.dir("../shipped")))
        }
        variant.sources.assets?.addGeneratedSourceDirectory(ship, Ship::made)
    }
}
