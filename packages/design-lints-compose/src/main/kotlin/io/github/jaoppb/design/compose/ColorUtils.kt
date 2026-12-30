package io.github.jaoppb.design.compose

import org.jetbrains.kotlin.psi.KtCallExpression
import org.jetbrains.kotlin.psi.KtConstantExpression
import org.jetbrains.kotlin.psi.KtDotQualifiedExpression
import org.jetbrains.kotlin.psi.KtExpression
import org.jetbrains.kotlin.psi.KtPrefixExpression
import org.jetbrains.kotlin.psi.KtValueArgument

internal sealed interface ParsedColor {
    data object Sentinel : ParsedColor
    data class Literal(val hex: String) : ParsedColor
    data object Computed : ParsedColor
}

internal object ColorUtils {
    private val NAMED_COLORS = mapOf(
        "androidx.compose.ui.graphics.Color.Companion.Black" to "#000000",
        "androidx.compose.ui.graphics.Color.Companion.White" to "#ffffff",
        "androidx.compose.ui.graphics.Color.Companion.Red" to "#ff0000",
        "androidx.compose.ui.graphics.Color.Companion.Green" to "#00ff00",
        "androidx.compose.ui.graphics.Color.Companion.Blue" to "#0000ff",
        "androidx.compose.ui.graphics.Color.Companion.Gray" to "#888888",
        "androidx.compose.ui.graphics.Color.Companion.DarkGray" to "#444444",
        "androidx.compose.ui.graphics.Color.Companion.LightGray" to "#cccccc",
        "androidx.compose.ui.graphics.Color.Companion.Cyan" to "#00ffff",
        "androidx.compose.ui.graphics.Color.Companion.Magenta" to "#ff00ff",
        "androidx.compose.ui.graphics.Color.Companion.Yellow" to "#ffff00",
        "androidx.compose.ui.graphics.Color.Black" to "#000000",
        "androidx.compose.ui.graphics.Color.White" to "#ffffff",
        "androidx.compose.ui.graphics.Color.Red" to "#ff0000",
        "androidx.compose.ui.graphics.Color.Green" to "#00ff00",
        "androidx.compose.ui.graphics.Color.Blue" to "#0000ff",
        "androidx.compose.ui.graphics.Color.Gray" to "#888888",
        "androidx.compose.ui.graphics.Color.DarkGray" to "#444444",
        "androidx.compose.ui.graphics.Color.LightGray" to "#cccccc",
        "androidx.compose.ui.graphics.Color.Cyan" to "#00ffff",
        "androidx.compose.ui.graphics.Color.Magenta" to "#ff00ff",
        "androidx.compose.ui.graphics.Color.Yellow" to "#ffff00",
    )

    private val SENTINEL_COLORS = setOf(
        "androidx.compose.ui.graphics.Color.Companion.Transparent",
        "androidx.compose.ui.graphics.Color.Companion.Unspecified",
        "androidx.compose.ui.graphics.Color.Transparent",
        "androidx.compose.ui.graphics.Color.Unspecified",
    )

    fun isPureSurfaceHex(hex: String): Boolean {
        val lower = hex.lowercase()
        return lower == "#000000" || lower == "#ffffff"
    }

    fun parseNamedColor(fqName: String): ParsedColor? {
        if (fqName in SENTINEL_COLORS) return ParsedColor.Sentinel
        val hex = NAMED_COLORS[fqName] ?: return null
        return ParsedColor.Literal(hex)
    }

    fun parseColorCall(call: KtCallExpression): ParsedColor {
        val args = call.valueArguments
        if (args.isEmpty()) return ParsedColor.Computed
        if (args.size == 1) {
            val expr = args[0].getArgumentExpression() ?: return ParsedColor.Computed
            val rawLong = parseLongLiteral(expr) ?: return ParsedColor.Computed
            return ParsedColor.Literal(argbLongToHex(rawLong))
        }
        val map = extractNamedOrPositional(args, listOf("red", "green", "blue", "alpha"))
            ?: return ParsedColor.Computed
        val rExpr = map["red"] ?: return ParsedColor.Computed
        val gExpr = map["green"] ?: return ParsedColor.Computed
        val bExpr = map["blue"] ?: return ParsedColor.Computed
        val aExpr = map["alpha"]

        val rInt = parseIntLiteral(rExpr)
        val gInt = parseIntLiteral(gExpr)
        val bInt = parseIntLiteral(bExpr)
        if (rInt != null && gInt != null && bInt != null) {
            val aInt = if (aExpr != null) parseIntLiteral(aExpr) ?: return ParsedColor.Computed else 255
            return ParsedColor.Literal(rgbaToHex(rInt, gInt, bInt, aInt))
        }

        val rFloat = parseFloatLiteral(rExpr)
        val gFloat = parseFloatLiteral(gExpr)
        val bFloat = parseFloatLiteral(bExpr)
        if (rFloat != null && gFloat != null && bFloat != null) {
            val aFloat = if (aExpr != null) parseFloatLiteral(aExpr) ?: return ParsedColor.Computed else 1f
            return ParsedColor.Literal(
                rgbaToHex(
                    (rFloat * 255f + 0.5f).toInt().coerceIn(0, 255),
                    (gFloat * 255f + 0.5f).toInt().coerceIn(0, 255),
                    (bFloat * 255f + 0.5f).toInt().coerceIn(0, 255),
                    (aFloat * 255f + 0.5f).toInt().coerceIn(0, 255),
                )
            )
        }
        return ParsedColor.Computed
    }

    private fun extractNamedOrPositional(
        args: List<KtValueArgument>,
        names: List<String>,
    ): Map<String, KtExpression>? {
        val result = mutableMapOf<String, KtExpression>()
        var positional = 0
        for (arg in args) {
            val expr = arg.getArgumentExpression() ?: return null
            val name = arg.getArgumentName()?.asName?.asString()
            if (name != null) {
                result[name] = expr
            } else if (positional < names.size) {
                result[names[positional++]] = expr
            }
        }
        return result
    }

    private fun argbLongToHex(argb: Long): String {
        val a = ((argb ushr 24) and 0xFF).toInt()
        val r = ((argb ushr 16) and 0xFF).toInt()
        val g = ((argb ushr 8) and 0xFF).toInt()
        val b = (argb and 0xFF).toInt()
        return rgbaToHex(r, g, b, a)
    }

    private fun rgbaToHex(r: Int, g: Int, b: Int, a: Int): String {
        val rc = r.coerceIn(0, 255)
        val gc = g.coerceIn(0, 255)
        val bc = b.coerceIn(0, 255)
        val ac = a.coerceIn(0, 255)
        return if (ac == 255) {
            "#%02x%02x%02x".format(rc, gc, bc)
        } else {
            "#%02x%02x%02x%02x".format(rc, gc, bc, ac)
        }
    }

    fun parseLongLiteral(expr: KtExpression): Long? {
        val text = exprText(expr)?.replace("_", "")?.removeSuffix("UL")?.removeSuffix("ul")
            ?.removeSuffix("L")?.removeSuffix("l") ?: return null
        return when {
            text.startsWith("0x", ignoreCase = true) -> text.substring(2).toULongOrNull(16)?.toLong()
            else -> text.toLongOrNull()
        }
    }

    fun parseIntLiteral(expr: KtExpression): Int? {
        val text = exprText(expr)?.replace("_", "") ?: return null
        if (text.endsWith("f", ignoreCase = true) || text.contains('.')) return null
        return when {
            text.startsWith("0x", ignoreCase = true) -> text.substring(2).toIntOrNull(16)
            else -> text.toIntOrNull()
        }
    }

    fun parseFloatLiteral(expr: KtExpression): Float? {
        val text = exprText(expr)?.replace("_", "")?.removeSuffix("f")?.removeSuffix("F") ?: return null
        return text.toFloatOrNull()
    }

    fun parseUnitLiteral(expr: KtExpression, unitSuffix: String): Double? {
        val dot = expr as? KtDotQualifiedExpression ?: return null
        val selector = dot.selectorExpression?.text ?: return null
        if (selector != unitSuffix) return null
        val receiver = dot.receiverExpression
        return parseFloatLiteral(receiver)?.toDouble()
    }

    private fun exprText(expr: KtExpression): String? = when (expr) {
        is KtConstantExpression -> expr.text
        is KtPrefixExpression -> expr.text
        else -> null
    }
}
