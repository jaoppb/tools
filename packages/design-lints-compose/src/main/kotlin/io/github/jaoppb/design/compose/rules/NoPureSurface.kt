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
import org.jetbrains.kotlin.psi.KtExpression
import org.jetbrains.kotlin.psi.KtFile
import org.jetbrains.kotlin.psi.KtReferenceExpression
import org.jetbrains.kotlin.psi.KtTreeVisitorVoid

internal class NoPureSurface(config: Config) : DesignRule(
    config = config,
    description = "Flags pure #000000 or #ffffff in surface/background calls outside theme_layer.",
    catalogueId = "design/no-pure-surface",
) {
    override fun checkFile(file: KtFile, catalogue: Catalogue) {
        val themeLayer = catalogue.stringListParam("design/no-raw-color", "theme_layer")
        if (PathUtils.isInLayer(file, catalogue.rootDir, themeLayer)) return

        analyze(file) {
            val session = contextOf<KaSession>()
            file.accept(object : KtTreeVisitorVoid() {
                override fun visitCallExpression(expression: KtCallExpression) {
                    super.visitCallExpression(expression)
                    val fqName = with(session) { resolvedCallableFqName(expression) } ?: return
                    val colorExpr = extractSurfaceColorExpr(fqName, expression) ?: return
                    val hex = with(session) { resolvePureHex(colorExpr) } ?: return
                    reportDesign(colorExpr, "pure surface color $hex outside theme_layer")
                }
            })
        }
    }

    private fun extractSurfaceColorExpr(fqName: String, call: KtCallExpression): KtExpression? {
        return when {
            fqName == "${ComposePackages.FOUNDATION}.background" ->
                namedOrFirst(call, "color")
            fqName == "${ComposePackages.MATERIAL3}.Surface" ->
                call.valueArguments.firstOrNull { it.getArgumentName()?.asName?.asString() == "color" }
                    ?.getArgumentExpression()
            fqName == "${ComposePackages.MATERIAL3}.Scaffold" ->
                call.valueArguments.firstOrNull { it.getArgumentName()?.asName?.asString() == "containerColor" }
                    ?.getArgumentExpression()
            fqName.startsWith("${ComposePackages.MATERIAL3}.CardDefaults.") && fqName.endsWith("Colors") ->
                namedOrFirst(call, "containerColor")
            else -> null
        }
    }

    private fun namedOrFirst(call: KtCallExpression, name: String): KtExpression? {
        val named = call.valueArguments.firstOrNull { it.getArgumentName()?.asName?.asString() == name }
        if (named != null) return named.getArgumentExpression()
        return call.valueArguments.firstOrNull { !it.isNamed() }?.getArgumentExpression()
    }

    private fun KaSession.resolvePureHex(expr: KtExpression): String? {
        val parsed = when (expr) {
            is KtCallExpression -> {
                val fq = resolvedCallableFqName(expr) ?: return null
                if (fq != "${ComposePackages.GRAPHICS}.Color") return null
                ColorUtils.parseColorCall(expr)
            }
            is KtDotQualifiedExpression -> {
                val sel = expr.selectorExpression as? KtReferenceExpression ?: return null
                val fq = resolvedReferenceFqName(sel) ?: return null
                ColorUtils.parseNamedColor(fq) ?: return null
            }
            else -> return null
        }
        val literal = parsed as? ParsedColor.Literal ?: return null
        return if (ColorUtils.isPureSurfaceHex(literal.hex)) literal.hex else null
    }
}
