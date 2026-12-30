package io.github.jaoppb.design.compose.rules

import dev.detekt.api.Config
import io.github.jaoppb.design.compose.Catalogue
import io.github.jaoppb.design.compose.ComposePackages
import io.github.jaoppb.design.compose.DesignRule
import io.github.jaoppb.design.compose.resolvedCallableFqName
import org.jetbrains.kotlin.analysis.api.KaSession
import org.jetbrains.kotlin.analysis.api.session.analyze
import org.jetbrains.kotlin.psi.KtBinaryExpression
import org.jetbrains.kotlin.psi.KtCallExpression
import org.jetbrains.kotlin.psi.KtConstantExpression
import org.jetbrains.kotlin.psi.KtDotQualifiedExpression
import org.jetbrains.kotlin.psi.KtExpression
import org.jetbrains.kotlin.psi.KtFile
import org.jetbrains.kotlin.psi.KtTreeVisitorVoid

internal class MissingSemantics(config: Config) : DesignRule(
    config = config,
    description = "Flags clickable modifiers without role/onClickLabel/semantics and Icon/Image with null contentDescription inside clickables.",
    catalogueId = "design/missing-semantics",
) {
    private val clickableFqns = setOf(
        "${ComposePackages.FOUNDATION}.clickable",
        "${ComposePackages.FOUNDATION}.combinedClickable",
    )

    private val iconImageFqns = setOf(
        "${ComposePackages.MATERIAL3}.Icon",
        "${ComposePackages.FOUNDATION}.Image",
    )

    override fun checkFile(file: KtFile, catalogue: Catalogue) {
        analyze(file) {
            val session = contextOf<KaSession>()
            file.accept(object : KtTreeVisitorVoid() {
                override fun visitCallExpression(expression: KtCallExpression) {
                    super.visitCallExpression(expression)
                    val fqName = with(session) { resolvedCallableFqName(expression) } ?: return
                    if (fqName in clickableFqns) {
                        if (!with(session) { hasClickableSemantics(expression) }) {
                            reportDesign(
                                expression,
                                "clickable modifier missing role, onClickLabel, or semantics",
                            )
                        }
                        return
                    }

                    if (fqName in iconImageFqns && hasNullContentDescription(expression)) {
                        if (with(session) { isInsideClickableComposable(expression) }) {
                            reportDesign(
                                expression,
                                "${fqName.substringAfterLast('.')} inside clickable has contentDescription = null",
                            )
                        }
                    }
                }
            })
        }
    }

    private fun KaSession.hasClickableSemantics(call: KtCallExpression): Boolean {
        val hasParam = call.valueArguments.any { arg ->
            val name = arg.getArgumentName()?.asName?.asString()
            name == "role" || name == "onClickLabel"
        }
        if (hasParam) return true

        val chainCalls = collectModifierChainCalls(call)
        return chainCalls.any { chainCall ->
            val fq = resolvedCallableFqName(chainCall)
            fq == "${ComposePackages.SEMANTICS}.semantics" && semanticsLambdaProvidesInfo(chainCall)
        }
    }

    private fun semanticsLambdaProvidesInfo(call: KtCallExpression): Boolean {
        val lambda = call.lambdaArguments.firstOrNull()?.getLambdaExpression()
            ?: call.valueArguments.lastOrNull()?.getArgumentExpression()
            ?: return false
        var found = false
        lambda.accept(object : KtTreeVisitorVoid() {
            override fun visitBinaryExpression(expression: KtBinaryExpression) {
                super.visitBinaryExpression(expression)
                val lhs = expression.left?.text?.trim()
                if (lhs == "contentDescription" || lhs == "role") {
                    found = true
                }
            }
        })
        return found
    }

    private fun hasNullContentDescription(call: KtCallExpression): Boolean {
        val arg = call.valueArguments.firstOrNull {
            it.getArgumentName()?.asName?.asString() == "contentDescription"
        } ?: return false
        val expr = arg.getArgumentExpression() as? KtConstantExpression ?: return false
        return expr.text == "null"
    }

    private fun KaSession.isInsideClickableComposable(element: KtCallExpression): Boolean {
        var parent = element.parent
        while (parent != null) {
            if (parent is KtCallExpression) {
                val hasClickableMod = parent.valueArguments.any { arg ->
                    val argName = arg.getArgumentName()?.asName?.asString()
                    (argName == null || argName == "modifier") &&
                        arg.getArgumentExpression()?.let { containsClickableCall(it) } == true
                }
                if (hasClickableMod) {
                    return true
                }
            }
            parent = parent.parent
        }
        return false
    }

    private fun KaSession.containsClickableCall(expr: KtExpression): Boolean {
        var found = false
        expr.accept(object : KtTreeVisitorVoid() {
            override fun visitCallExpression(expression: KtCallExpression) {
                super.visitCallExpression(expression)
                val fq = resolvedCallableFqName(expression)
                if (fq in clickableFqns) {
                    found = true
                }
            }
        })
        return found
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
        val calls = mutableListOf<KtCallExpression>()
        var current: KtExpression? = top
        while (current is KtDotQualifiedExpression) {
            (current.selectorExpression as? KtCallExpression)?.let { calls.add(it) }
            current = current.receiverExpression
        }
        if (current is KtCallExpression) {
            calls.add(current)
        }
        return calls
    }
}
