package io.github.jaoppb.design.compose.rules

import dev.detekt.api.Config
import io.github.jaoppb.design.compose.Catalogue
import io.github.jaoppb.design.compose.ColorUtils
import io.github.jaoppb.design.compose.ComposeClosedLists
import io.github.jaoppb.design.compose.ComposePackages
import io.github.jaoppb.design.compose.DesignRule
import io.github.jaoppb.design.compose.resolvedCallableFqName
import org.jetbrains.kotlin.analysis.api.KaSession
import org.jetbrains.kotlin.analysis.api.session.analyze
import org.jetbrains.kotlin.psi.KtCallExpression
import org.jetbrains.kotlin.psi.KtDotQualifiedExpression
import org.jetbrains.kotlin.psi.KtExpression
import org.jetbrains.kotlin.psi.KtFile
import org.jetbrains.kotlin.psi.KtTreeVisitorVoid

internal class TapTargetMin(config: Config) : DesignRule(
    config = config,
    description = "Flags clickable modifier chains and closed-list M3 controls with literal dp dimensions below min.",
    catalogueId = "design/tap-target-min",
) {
    override fun checkFile(file: KtFile, catalogue: Catalogue) {
        val minDp = catalogue.doubleParam(catalogueId, "min", 44.0)
        val reported = mutableSetOf<KtCallExpression>()

        analyze(file) {
            val session = contextOf<KaSession>()
            file.accept(object : KtTreeVisitorVoid() {
                override fun visitCallExpression(expression: KtCallExpression) {
                    super.visitCallExpression(expression)
                    val fqName = with(session) { resolvedCallableFqName(expression) } ?: return

                    if (fqName in ComposeClosedLists.TAP_TARGET_MODIFIER_FQNS) {
                        val chainCalls = collectModifierChainCalls(expression)
                        with(session) { checkSizeCalls(chainCalls, minDp, reported) }
                        return
                    }

                    if (fqName.startsWith("${ComposePackages.MATERIAL3}.")) {
                        val shortName = fqName.substringAfter("${ComposePackages.MATERIAL3}.")
                        val isTarget = shortName in ComposeClosedLists.TAP_TARGET_M3_CONTROLS ||
                            (shortName in ComposeClosedLists.TAP_TARGET_M3_OVERLOAD_CONTROLS && hasOnClick(expression))
                        if (isTarget) {
                            val modArg = expression.valueArguments.firstOrNull {
                                it.getArgumentName()?.asName?.asString() == "modifier"
                            }?.getArgumentExpression()
                            if (modArg != null) {
                                val chainCalls = collectCallsInExpression(modArg)
                                with(session) { checkSizeCalls(chainCalls, minDp, reported) }
                            }
                        }
                    }
                }
            })
        }
    }

    private fun hasOnClick(call: KtCallExpression): Boolean {
        return call.valueArguments.any { it.getArgumentName()?.asName?.asString() == "onClick" }
    }

    private fun collectModifierChainCalls(call: KtCallExpression): List<KtCallExpression> {
        var top: KtExpression = call
        while (top.parent is KtDotQualifiedExpression) {
            val parentDot = top.parent as KtDotQualifiedExpression
            if (parentDot.receiverExpression == top || parentDot.selectorExpression == top) {
                top = parentDot
            } else {
                break
            }
        }
        return collectCallsInExpression(top)
    }

    private fun collectCallsInExpression(expr: KtExpression): List<KtCallExpression> {
        val calls = mutableListOf<KtCallExpression>()
        var current: KtExpression? = expr
        while (current is KtDotQualifiedExpression) {
            (current.selectorExpression as? KtCallExpression)?.let { calls.add(it) }
            current = current.receiverExpression
        }
        if (current is KtCallExpression) {
            calls.add(current)
        }
        return calls
    }

    private fun KaSession.checkSizeCalls(
        calls: List<KtCallExpression>,
        minDp: Double,
        reported: MutableSet<KtCallExpression>,
    ) {
        for (call in calls) {
            if (call in reported) continue
            val fqName = resolvedCallableFqName(call) ?: continue
            if (fqName !in ComposeClosedLists.SIZE_MODIFIER_FQNS) continue
            val shortName = fqName.substringAfterLast('.')
            val below = if (shortName == "sizeIn") {
                findBelowMinSizeIn(call, minDp)
            } else {
                findBelowMinDimension(call, minDp)
            }
            if (below != null) {
                reported.add(call)
                reportDesign(call, "tap target ${below}dp is below minimum ${minDp.toInt()}dp")
            }
        }
    }

    private fun findBelowMinDimension(call: KtCallExpression, minDp: Double): Double? {
        for (arg in call.valueArguments) {
            val expr = arg.getArgumentExpression() ?: continue
            val value = ColorUtils.parseUnitLiteral(expr, "dp") ?: continue
            if (value < minDp) return value
        }
        return null
    }

    private fun findBelowMinSizeIn(call: KtCallExpression, minDp: Double): Double? {
        val positionalNames = listOf("minWidth", "minHeight", "maxWidth", "maxHeight")
        call.valueArguments.forEachIndexed { idx, arg ->
            val name = arg.getArgumentName()?.asName?.asString() ?: positionalNames.getOrNull(idx)
            if (name == "minWidth" || name == "minHeight") {
                val expr = arg.getArgumentExpression() ?: return@forEachIndexed
                val value = ColorUtils.parseUnitLiteral(expr, "dp") ?: return@forEachIndexed
                if (value < minDp) return value
            }
        }
        return null
    }
}
