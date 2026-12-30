package io.github.jaoppb.design.compose.rules

import dev.detekt.api.Config
import io.github.jaoppb.design.compose.Catalogue
import io.github.jaoppb.design.compose.ComposePackages
import io.github.jaoppb.design.compose.DesignRule
import io.github.jaoppb.design.compose.PathUtils
import io.github.jaoppb.design.compose.resolvedCallableFqName
import org.jetbrains.kotlin.analysis.api.KaSession
import org.jetbrains.kotlin.analysis.api.session.analyze
import org.jetbrains.kotlin.psi.KtCallExpression
import org.jetbrains.kotlin.psi.KtFile
import org.jetbrains.kotlin.psi.KtTreeVisitorVoid

internal class NoInlineTextStyle(config: Config) : DesignRule(
    config = config,
    description = "Flags TextStyle(...) and inline fontSize/fontFamily/fontWeight arguments outside typography_layer.",
    catalogueId = "design/no-inline-text-style",
) {
    private val inlineParams = setOf("fontSize", "fontFamily", "fontWeight")

    override fun checkFile(file: KtFile, catalogue: Catalogue) {
        val typographyLayer = catalogue.stringListParam(catalogueId, "typography_layer")
        if (PathUtils.isInLayer(file, catalogue.rootDir, typographyLayer)) return

        analyze(file) {
            val session = contextOf<KaSession>()
            file.accept(object : KtTreeVisitorVoid() {
                override fun visitCallExpression(expression: KtCallExpression) {
                    super.visitCallExpression(expression)
                    val fqName = with(session) { resolvedCallableFqName(expression) } ?: return
                    if (fqName == "${ComposePackages.TEXT}.TextStyle") {
                        reportDesign(expression, "inline TextStyle(...) outside typography layer")
                        return
                    }
                    if (!fqName.startsWith("androidx.compose.")) return
                    for (arg in expression.valueArguments) {
                        val name = arg.getArgumentName()?.asName?.asString() ?: continue
                        if (name in inlineParams) {
                            reportDesign(arg, "inline $name outside typography layer")
                        }
                    }
                }
            })
        }
    }
}
