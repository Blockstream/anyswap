// The Kotlin bindings over the library this workspace builds, and the swaps
// example the integration suite runs on them.

plugins {
    kotlin("jvm") version "2.5.0"
    application
}

repositories {
    mavenCentral()
}

dependencies {
    implementation("net.java.dev.jna:jna:5.19.1")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.11.0")
}

val workspace: File = rootDir.resolve("../../..").canonicalFile
val libraryDir: File = workspace.resolve("target/debug")
val bindings = layout.buildDirectory.dir("generated/uniffi")

val cargoBuild = tasks.register<Exec>("cargoBuild") {
    workingDir = workspace
    commandLine("cargo", "build", "-p", "anyswap-ffi", "--locked")
}

val generateBindings = tasks.register<Exec>("generateBindings") {
    dependsOn(cargoBuild)
    workingDir = workspace
    outputs.dir(bindings)
    // Cargo knows when the library changed; Gradle does not.
    outputs.upToDateWhen { false }
    doFirst { delete(bindings) }
    commandLine(
        "cargo", "run", "-p", "anyswap-ffi", "--features", "cli", "--bin", "uniffi-bindgen", "--locked", "--",
        "generate", "--library", libraryDir.resolve(System.mapLibraryName("anyswap")).path,
        "--language", "kotlin", "--no-format", "--out-dir", bindings.get().asFile.path,
    )
}

kotlin {
    sourceSets.main {
        kotlin.srcDir(generateBindings)
        kotlin.srcDir("examples")
    }
}

application {
    applicationName = "swaps"
    mainClass = "SwapsKt"
    applicationDefaultJvmArgs = listOf("-Djna.library.path=$libraryDir")
}
