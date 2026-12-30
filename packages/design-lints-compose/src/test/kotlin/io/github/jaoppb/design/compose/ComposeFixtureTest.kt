package io.github.jaoppb.design.compose

import dev.detekt.api.Issue
import dev.detekt.api.Severity
import dev.detekt.core.tooling.DefaultDetektProvider
import dev.detekt.tooling.api.AnalysisMode
import dev.detekt.tooling.api.AnalysisResult
import dev.detekt.tooling.api.IssuesFound
import dev.detekt.tooling.api.UnexpectedError
import dev.detekt.tooling.api.spec.ProcessingSpec
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNotNull
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Files
import java.nio.file.Path

class ComposeFixtureTest {
    private fun fixtureDir(): Path {
        val candidates = listOf(
            Path.of("../../crates/core/tests/fixtures/design/compose"),
            Path.of("crates/core/tests/fixtures/design/compose"),
        )
        return candidates.first { Files.isDirectory(it) }.toAbsolutePath().normalize()
    }

    private fun runDetekt(
        tempDir: Path,
        rulesJsonPath: Path,
        paths: List<Path>,
        rootDir: Path = fixtureDir(),
    ): AnalysisResult {
        val configFile = tempDir.resolve("detekt.yml")
        Files.writeString(
            configFile,
            """
            design:
              active: true
              rules: "$rulesJsonPath"
              root: "$rootDir"
            """.trimIndent(),
        )
        val stdlibPath = Path.of(Unit::class.java.protectionDomain.codeSource.location.toURI())
        val spec = ProcessingSpec {
            project {
                basePath = rootDir
                inputPaths = paths
                analysisMode = AnalysisMode.Full
            }
            config {
                configPaths = listOf(configFile)
                useDefaultConfig = true
            }
            rules {
                activateAllRules = false
            }
            compiler {
                jdkHome = Path.of(System.getProperty("java.home"))
                jvmTarget = "17"
                classpath = listOf(stdlibPath)
            }
            extensions {
                fromClassloader { ComposeFixtureTest::class.java.classLoader }
            }
        }
        return DefaultDetektProvider().get(spec).run()
    }

    private fun issuesFor(issues: List<Issue>, fileName: String, ruleId: String): List<Issue> {
        return issues.filter {
            it.location.path.endsWith(fileName) && it.message.startsWith("$ruleId:")
        }
    }

    @Test
    fun `fixture exercises all 7 rules with passing and failing cases`(@TempDir tempDir: Path) {
        val fixture = fixtureDir()
        val result = runDetekt(
            tempDir = tempDir,
            rulesJsonPath = fixture.resolve("rules.json"),
            paths = listOf(fixture.resolve("stub"), fixture.resolve("ui")),
        )
        assertTrue(
            result.error == null || result.error is IssuesFound,
            "Expected no fatal detekt error, got: ${result.error}",
        )
        val issues = result.container?.issues ?: emptyList()

        // Layer & atoms_dir files must have zero findings
        assertEquals(emptyList<Issue>(), issues.filter { it.location.path.endsWith("ui/theme.kt") })
        assertEquals(emptyList<Issue>(), issues.filter { it.location.path.endsWith("ui/typography.kt") })
        assertEquals(emptyList<Issue>(), issues.filter { it.location.path.endsWith("ui/atoms/Atoms.kt") })

        assertEquals(4, issuesFor(issues, "NoRawColor.kt", "design/no-raw-color").size)
        assertEquals(4, issuesFor(issues, "NoInlineTextStyle.kt", "design/no-inline-text-style").size)
        assertEquals(8, issuesFor(issues, "TapTargetMin.kt", "design/tap-target-min").size)
        assertEquals(4, issuesFor(issues, "AtomsLocation.kt", "design/atoms-location").size)
        assertEquals(4, issuesFor(issues, "MissingSemantics.kt", "design/missing-semantics").size)
        assertEquals(7, issuesFor(issues, "NoPureSurface.kt", "design/no-pure-surface").size)
        assertEquals(2, issuesFor(issues, "MinBodyFontSize.kt", "design/min-body-font-size").size)
    }

    @Test
    fun `missing rules catalogue fails naming tools design rules`(@TempDir tempDir: Path) {
        val fixture = fixtureDir()
        val missing = tempDir.resolve("does-not-exist/rules.json")
        val result = runDetekt(
            tempDir = tempDir,
            rulesJsonPath = missing,
            paths = listOf(fixture.resolve("stub"), fixture.resolve("ui/NoRawColor.kt")),
        )
        val err = result.error as? UnexpectedError
        assertNotNull(err, "Expected UnexpectedError on missing rules.json, got: ${result.error}")
        val detail = "${err?.message} ${err?.cause?.message}"
        assertTrue(
            detail.contains("tools design rules"),
            "Expected error to mention 'tools design rules', got: $detail",
        )
    }

    @Test
    fun `unknown catalogue version fails naming tools design rules`(@TempDir tempDir: Path) {
        val fixture = fixtureDir()
        val badRules = tempDir.resolve("rules.json")
        Files.writeString(badRules, """{"version": 99, "rules": []}""")
        val result = runDetekt(
            tempDir = tempDir,
            rulesJsonPath = badRules,
            paths = listOf(fixture.resolve("stub"), fixture.resolve("ui/NoRawColor.kt")),
        )
        val err = result.error as? UnexpectedError
        assertNotNull(err, "Expected UnexpectedError on unknown version, got: ${result.error}")
        val detail = "${err?.message} ${err?.cause?.message}"
        assertTrue(
            detail.contains("tools design rules"),
            "Expected error to mention 'tools design rules', got: $detail",
        )
    }

    @Test
    fun `catalogue controls rule activation and severity without editing detekt yml`(@TempDir tempDir: Path) {
        val fixture = fixtureDir()

        // 1. Omitting design/no-raw-color disables it
        val omitted = tempDir.resolve("omitted-rules.json")
        Files.writeString(omitted, """{"version": 1, "rules": []}""")
        val omittedRes = runDetekt(
            tempDir = tempDir.resolve("run1").also { Files.createDirectories(it) },
            rulesJsonPath = omitted,
            paths = listOf(fixture.resolve("stub"), fixture.resolve("ui/NoRawColor.kt")),
        )
        assertNull(omittedRes.error)
        assertEquals(0, omittedRes.container?.issues?.size ?: 0)

        // 2. Changing severity to warning changes Issue.severity without editing detekt.yml
        val warningRules = tempDir.resolve("warning-rules.json")
        Files.writeString(
            warningRules,
            """
            {
              "version": 1,
              "rules": [
                {
                  "id": "design/no-raw-color",
                  "severity": "warning",
                  "params": {
                    "allowed_colors": ["#0a0a0a", "#f18522"],
                    "theme_layer": ["ui/theme.kt"]
                  }
                }
              ]
            }
            """.trimIndent(),
        )
        val warnRes = runDetekt(
            tempDir = tempDir.resolve("run2").also { Files.createDirectories(it) },
            rulesJsonPath = warningRules,
            paths = listOf(fixture.resolve("stub"), fixture.resolve("ui/NoRawColor.kt")),
        )
        assertNull(warnRes.error)
        val warnIssues = (warnRes.container?.issues ?: emptyList())
            .filter { it.location.path.endsWith("NoRawColor.kt") }
        assertEquals(4, warnIssues.size)
        assertTrue(warnIssues.all { it.severity == Severity.Warning })
    }
}
