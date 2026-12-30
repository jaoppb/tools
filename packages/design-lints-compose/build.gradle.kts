plugins {
    kotlin("jvm") version "2.5.0"
}

group = "io.github.jaoppb"
version = "0.1.0"

repositories {
    mavenCentral()
}

dependencyLocking {
    lockAllConfigurations()
}

dependencies {
    compileOnly("dev.detekt:detekt-api:2.0.0-alpha.8")

    testImplementation("dev.detekt:detekt-api:2.0.0-alpha.8")
    testImplementation("dev.detekt:detekt-test:2.0.0-alpha.8")
    testImplementation("dev.detekt:detekt-core:2.0.0-alpha.8")
    testImplementation("org.junit.jupiter:junit-jupiter:5.11.4")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

kotlin {
    jvmToolchain(17)
    compilerOptions {
        freeCompilerArgs.add("-opt-in=org.jetbrains.kotlin.analysis.api.KaExperimentalApi")
    }
}

tasks.test {
    useJUnitPlatform()
}
