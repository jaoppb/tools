package io.github.jaoppb.design.compose

import java.nio.file.Files
import java.nio.file.Path

internal data class RuleEntry(
    val id: String,
    val severity: String,
    val params: Map<String, Any?>,
)

internal data class Catalogue(
    val version: Long,
    val rootDir: Path,
    val rules: Map<String, RuleEntry>,
) {
    fun rule(id: String): RuleEntry? = rules[id]

    fun stringListParam(ruleId: String, key: String): List<String> {
        val raw = rules[ruleId]?.params?.get(key) as? List<*> ?: return emptyList()
        return raw.mapNotNull { it as? String }
    }

    fun stringParam(ruleId: String, key: String): String? {
        return rules[ruleId]?.params?.get(key) as? String
    }

    fun doubleParam(ruleId: String, key: String, default: Double): Double {
        val raw = rules[ruleId]?.params?.get(key) as? Number ?: return default
        return raw.toDouble()
    }

    companion object {
        const val SUPPORTED_VERSION: Long = 1L
        const val DEFAULT_RULES_PATH: String = "design/rules.json"

        fun load(
            rulesPathConfig: String?,
            rootConfig: String?,
            sourceFilePath: String? = null,
        ): Catalogue {
            val rulesPathStr = rulesPathConfig?.takeIf { it.isNotBlank() } ?: DEFAULT_RULES_PATH
            val explicitRoot = rootConfig?.takeIf { it.isNotBlank() }?.let {
                Path.of(it).toAbsolutePath().normalize()
            }

            val candidate = Path.of(rulesPathStr)
            val resolvedRulesPath = when {
                candidate.isAbsolute -> candidate.normalize()
                explicitRoot != null && Files.exists(explicitRoot.resolve(candidate)) ->
                    explicitRoot.resolve(candidate).normalize()
                Files.exists(candidate) -> candidate.toAbsolutePath().normalize()
                else -> findInAncestors(sourceFilePath, candidate)
                    ?: candidate.toAbsolutePath().normalize()
            }

            if (!Files.isRegularFile(resolvedRulesPath)) {
                error(
                    "design: rule catalogue not found at '$resolvedRulesPath'. " +
                        "Generate it with `tools design rules --format json > $rulesPathStr`."
                )
            }

            val rootDir = explicitRoot ?: inferRootDir(resolvedRulesPath)
            val content = Files.readString(resolvedRulesPath)
            val rootObj = JsonParser.parse(content) as? Map<*, *>
                ?: error(
                    "design: invalid rule catalogue at '$resolvedRulesPath' (expected JSON object). " +
                        "Regenerate it with `tools design rules --format json > $rulesPathStr`."
                )

            val versionNum = rootObj["version"] as? Number
                ?: error(
                    "design: missing 'version' in rule catalogue '$resolvedRulesPath'. " +
                        "Regenerate it with `tools design rules --format json > $rulesPathStr`."
                )
            val version = versionNum.toLong()
            if (version != SUPPORTED_VERSION) {
                error(
                    "design: unsupported rule catalogue version $version in '$resolvedRulesPath' " +
                        "(expected $SUPPORTED_VERSION). Regenerate it with `tools design rules --format json > $rulesPathStr`."
                )
            }

            val rawRules = rootObj["rules"] as? List<*> ?: emptyList<Any?>()
            val rulesMap = linkedMapOf<String, RuleEntry>()
            for (item in rawRules) {
                val obj = item as? Map<*, *> ?: continue
                val id = obj["id"] as? String ?: continue
                val severity = obj["severity"] as? String ?: "warning"
                @Suppress("UNCHECKED_CAST")
                val params = (obj["params"] as? Map<String, Any?>) ?: emptyMap()
                rulesMap[id] = RuleEntry(id = id, severity = severity, params = params)
            }

            return Catalogue(
                version = version,
                rootDir = rootDir,
                rules = rulesMap,
            )
        }

        private fun findInAncestors(sourceFilePath: String?, relative: Path): Path? {
            var dir = sourceFilePath?.let { Path.of(it).toAbsolutePath().normalize().parent }
            while (dir != null) {
                val probed = dir.resolve(relative).normalize()
                if (Files.isRegularFile(probed)) return probed
                dir = dir.parent
            }
            return null
        }

        private fun inferRootDir(rulesFile: Path): Path {
            val parent = rulesFile.parent ?: return Path.of(".").toAbsolutePath().normalize()
            return if (parent.fileName?.toString() == "design" && parent.parent != null) {
                parent.parent.normalize()
            } else {
                parent.normalize()
            }
        }
    }
}
