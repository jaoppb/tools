package io.github.jaoppb.design.compose.rules

import dev.detekt.api.Config
import io.github.jaoppb.design.compose.Catalogue
import io.github.jaoppb.design.compose.ComposeClosedLists
import io.github.jaoppb.design.compose.ComposePackages
import io.github.jaoppb.design.compose.DesignRule
import io.github.jaoppb.design.compose.PathUtils
import io.github.jaoppb.design.compose.resolvedCallableFqName
import org.jetbrains.kotlin.analysis.api.KaSession
import org.jetbrains.kotlin.analysis.api.session.analyze
import org.jetbrains.kotlin.psi.KtCallExpression
import org.jetbrains.kotlin.psi.KtFile
import org.jetbrains.kotlin.psi.KtTreeVisitorVoid

internal class AtomsLocation(config: Config) : DesignRule(
    config = config,
    description = "Flags closed-list Material 3 components used directly outside atoms_dir.",
    catalogueId = "design/atoms-location",
) {
    override fun checkFile(file: KtFile, catalogue: Catalogue) {
        val atomsDir = catalogue.stringParam(catalogueId, "atoms_dir")
        if (PathUtils.isInDir(file, catalogue.rootDir, atomsDir)) return

        analyze(file) {
            val session = contextOf<KaSession>()
            file.accept(object : KtTreeVisitorVoid() {
                override fun visitCallExpression(expression: KtCallExpression) {
                    super.visitCallExpression(expression)
                    val fqName = with(session) { resolvedCallableFqName(expression) } ?: return
                    if (!fqName.startsWith("${ComposePackages.MATERIAL3}.")) return
                    val shortName = fqName.substringAfter("${ComposePackages.MATERIAL3}.")
                    if (shortName in ComposeClosedLists.ATOMS_M3_CONTROLS) {
                        reportDesign(
                            expression,
                            "Material 3 '$shortName' used outside atoms_dir (${atomsDir ?: "unset"})",
                        )
                    }
                }
            })
        }
    }
}
