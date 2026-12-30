package io.github.jaoppb.design.compose

import org.jetbrains.kotlin.psi.KtFile
import java.nio.file.Path

internal object PathUtils {
    fun relativePath(file: KtFile, rootDir: Path): String {
        val rawPath = file.virtualFilePath
        val normalizedRaw = rawPath.replace('\\', '/')
        val absFile = Path.of(rawPath).toAbsolutePath().normalize()
        val absRoot = rootDir.toAbsolutePath().normalize()
        return if (absFile.startsWith(absRoot)) {
            absRoot.relativize(absFile).toString().replace('\\', '/')
        } else {
            normalizedRaw.trimStart('/')
        }
    }

    fun isInLayer(file: KtFile, rootDir: Path, layers: List<String>): Boolean {
        if (layers.isEmpty()) return false
        val rel = relativePath(file, rootDir)
        return layers.any { layer ->
            val norm = layer.replace('\\', '/').trimEnd('/')
            rel == norm || rel.startsWith("$norm/")
        }
    }

    fun isInDir(file: KtFile, rootDir: Path, dir: String?): Boolean {
        val norm = dir?.replace('\\', '/')?.trimEnd('/') ?: return false
        if (norm.isEmpty()) return false
        val rel = relativePath(file, rootDir)
        return rel == norm || rel.startsWith("$norm/")
    }
}
