package io.github.jaoppb.design.compose

import dev.detekt.api.Config
import dev.detekt.api.Entity
import dev.detekt.api.Finding
import dev.detekt.api.RequiresAnalysisApi
import dev.detekt.api.Rule
import dev.detekt.api.valueOrNull
import org.jetbrains.kotlin.psi.KtElement
import org.jetbrains.kotlin.psi.KtFile

internal abstract class DesignRule(
    config: Config,
    description: String,
    val catalogueId: String,
) : Rule(config, description), RequiresAnalysisApi {

    protected fun loadCatalogueOrNull(file: KtFile): Catalogue? {
        val parentCfg = config.parent.takeIf { it != Config.empty } ?: config
        val rulesPath = parentCfg.valueOrNull<String>("rules")
            ?: config.valueOrNull<String>("rules")
        val rootPath = parentCfg.valueOrNull<String>("root")
            ?: config.valueOrNull<String>("root")
        val catalogue = Catalogue.load(rulesPath, rootPath, file.virtualFilePath)
        val entry = catalogue.rule(catalogueId) ?: return null
        val configuredSeverity = config.valueOrNull<String>("severity")
        if (configuredSeverity != null && !entry.severity.equals(configuredSeverity, ignoreCase = true)) {
            return null
        }
        return catalogue
    }

    protected fun reportDesign(element: KtElement, detail: String) {
        report(Finding(Entity.from(element), "$catalogueId: $detail"))
    }

    abstract fun checkFile(file: KtFile, catalogue: Catalogue)

    final override fun visit(root: KtFile) {
        val catalogue = loadCatalogueOrNull(root) ?: return
        checkFile(root, catalogue)
    }
}
