package io.github.jaoppb.design.compose.rules

import dev.detekt.api.Config
import io.github.jaoppb.design.compose.Catalogue
import io.github.jaoppb.design.compose.ColorUtils
import io.github.jaoppb.design.compose.ComposePackages
import io.github.jaoppb.design.compose.DesignRule
import io.github.jaoppb.design.compose.PathUtils
import io.github.jaoppb.design.compose.resolvedCallableFqName
import org.jetbrains.kotlin.analysis.api.KaSession
import org.jetbrains.kotlin.analysis.api.session.analyze
import org.jetbrains.kotlin.psi.KtCallExpression
import org.jetbrains.kotlin.psi.KtFile
import org.jetbrains.kotlin.psi.KtTreeVisitorVoid

internal class MinBodyFontSize(config: Config) : DesignRule(
    config = config,
    description = "Flags literal body font sizes below min sp.",
    catalogueId = "design/min-body-font-size",
) {
    override fun checkFile(file: KtFile, catalogue: Catalogue) {
        val typographyLayer = catalogue.stringListParam("design/no-inline-text-style", "typography_layer")
        if (PathUtils.isInLayer(file, catalogue.rootDir, typographyLayer)) return

        val minSp = catalogue.doubleParam(catalogueId, "min", 14.0)

        analyze(file) {
            val session = contextOf<KaSession>()
            file.accept(object : KtTreeVisitorVoid() {
                override fun visitCallExpression(expression: KtCallExpression) {
                    super.visitCallExpression(expression)
                    val fqName = with(session) { resolvedCallableFqName(expression) } ?: return
                    if (!fqName.startsWith("androidx.compose.")) return
                    if (fqName != "${ComposePackages.MATERIAL3}.Text" &&
                        fqName != "${ComposePackages.TEXT}.TextStyle"
                    ) {
                        return
                    }
                    val fontSizeArg = expression.valueArguments.firstOrNull {
                        it.getArgumentName()?.asName?.asString() == "fontSize"
                    } ?: return
                    val expr = fontSizeArg.getArgumentExpression() ?: return
                    val spValue = ColorUtils.parseUnitLiteral(expr, "sp") ?: return
                    if (spValue < minSp) {
                        reportDesign(
                            fontSizeArg,
                            "body font size ${spValue}sp is below minimum ${minSp.toInt()}sp",
                        )
                    }
                }
            })
        }
    }
}
