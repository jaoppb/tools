package io.github.jaoppb.design.compose.rules

import dev.detekt.api.Config
import io.github.jaoppb.design.compose.Catalogue
import io.github.jaoppb.design.compose.ColorUtils
import io.github.jaoppb.design.compose.ComposePackages
import io.github.jaoppb.design.compose.DesignRule
import io.github.jaoppb.design.compose.ParsedColor
import io.github.jaoppb.design.compose.PathUtils
import io.github.jaoppb.design.compose.resolvedCallableFqName
import io.github.jaoppb.design.compose.resolvedReferenceFqName
import org.jetbrains.kotlin.analysis.api.KaSession
import org.jetbrains.kotlin.analysis.api.session.analyze
import org.jetbrains.kotlin.psi.KtCallExpression
import org.jetbrains.kotlin.psi.KtDotQualifiedExpression
import org.jetbrains.kotlin.psi.KtFile
import org.jetbrains.kotlin.psi.KtReferenceExpression

internal class NoRawColor(config: Config) : DesignRule(
    config = config,
    description = "Flags Color(...) literals and named Color.* constants not in allowed_colors outside theme_layer.",
    catalogueId = "design/no-raw-color",
) {
    override fun checkFile(file: KtFile, catalogue: Catalogue) {
        val themeLayer = catalogue.stringListParam(catalogueId, "theme_layer")
        if (PathUtils.isInLayer(file, catalogue.rootDir, themeLayer)) return

        val allowed = catalogue.stringListParam(catalogueId, "allowed_colors")
            .map { it.lowercase() }
            .toSet()

        analyze(file) {
            val session = contextOf<KaSession>()
            file.accept(object : org.jetbrains.kotlin.psi.KtTreeVisitorVoid() {
                override fun visitCallExpression(expression: KtCallExpression) {
                    super.visitCallExpression(expression)
                    val fqName = with(session) { resolvedCallableFqName(expression) } ?: return
                    if (fqName != "${ComposePackages.GRAPHICS}.Color") return

                    when (val parsed = ColorUtils.parseColorCall(expression)) {
                        ParsedColor.Sentinel -> Unit
                        ParsedColor.Computed -> reportDesign(
                            expression,
                            "computed Color(...) cannot be proven a design token",
                        )
                        is ParsedColor.Literal -> if (parsed.hex.lowercase() !in allowed) {
                            reportDesign(expression, "raw color ${parsed.hex} is not a design token")
                        }
                    }
                }

                override fun visitDotQualifiedExpression(expression: KtDotQualifiedExpression) {
                    super.visitDotQualifiedExpression(expression)
                    val selector = expression.selectorExpression as? KtReferenceExpression ?: return
                    val fqName = with(session) { resolvedReferenceFqName(selector) } ?: return
                    val parsed = ColorUtils.parseNamedColor(fqName) ?: return
                    when (parsed) {
                        ParsedColor.Sentinel -> Unit
                        ParsedColor.Computed -> Unit
                        is ParsedColor.Literal -> if (parsed.hex.lowercase() !in allowed) {
                            reportDesign(expression, "raw color ${parsed.hex} is not a design token")
                        }
                    }
                }
            })
        }
    }
}
