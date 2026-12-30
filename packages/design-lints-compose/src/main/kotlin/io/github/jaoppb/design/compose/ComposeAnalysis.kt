package io.github.jaoppb.design.compose

import org.jetbrains.kotlin.analysis.api.KaSession
import org.jetbrains.kotlin.analysis.api.resolution.KaCallableMemberCall
import org.jetbrains.kotlin.analysis.api.resolution.resolveSuccessfulCall
import org.jetbrains.kotlin.analysis.api.symbols.KaClassLikeSymbol
import org.jetbrains.kotlin.analysis.api.symbols.KaConstructorSymbol
import org.jetbrains.kotlin.analysis.api.symbols.KaEnumEntrySymbol
import org.jetbrains.kotlin.analysis.api.symbols.KaPropertySymbol
import org.jetbrains.kotlin.analysis.api.symbols.KaSymbol
import org.jetbrains.kotlin.analysis.api.types.KaClassType
import org.jetbrains.kotlin.idea.references.KtReference
import org.jetbrains.kotlin.psi.KtCallElement
import org.jetbrains.kotlin.psi.KtExpression
import org.jetbrains.kotlin.psi.KtReferenceExpression

internal object ComposePackages {
    const val GRAPHICS = "androidx.compose.ui.graphics"
    const val MATERIAL3 = "androidx.compose.material3"
    const val FOUNDATION = "androidx.compose.foundation"
    const val FOUNDATION_LAYOUT = "androidx.compose.foundation.layout"
    const val FOUNDATION_SELECTION = "androidx.compose.foundation.selection"
    const val TEXT = "androidx.compose.ui.text"
    const val SEMANTICS = "androidx.compose.ui.semantics"
}

internal object ComposeClosedLists {
    val ATOMS_M3_CONTROLS: Set<String> = setOf(
        "Button",
        "OutlinedButton",
        "TextButton",
        "ElevatedButton",
        "FilledTonalButton",
        "IconButton",
        "FilledIconButton",
        "FilledTonalIconButton",
        "OutlinedIconButton",
        "IconToggleButton",
        "FilledIconToggleButton",
        "FilledTonalIconToggleButton",
        "OutlinedIconToggleButton",
        "FloatingActionButton",
        "SmallFloatingActionButton",
        "LargeFloatingActionButton",
        "ExtendedFloatingActionButton",
        "TextField",
        "OutlinedTextField",
        "Checkbox",
        "TriStateCheckbox",
        "Switch",
        "RadioButton",
        "Slider",
        "RangeSlider",
        "AssistChip",
        "ElevatedAssistChip",
        "FilterChip",
        "ElevatedFilterChip",
        "InputChip",
        "SuggestionChip",
        "ElevatedSuggestionChip",
        "Card",
        "ElevatedCard",
        "OutlinedCard",
        "Surface",
    )

    val TAP_TARGET_M3_CONTROLS: Set<String> = setOf(
        "Button",
        "OutlinedButton",
        "TextButton",
        "ElevatedButton",
        "FilledTonalButton",
        "IconButton",
        "FilledIconButton",
        "FilledTonalIconButton",
        "OutlinedIconButton",
        "IconToggleButton",
        "FilledIconToggleButton",
        "FilledTonalIconToggleButton",
        "OutlinedIconToggleButton",
        "FloatingActionButton",
        "SmallFloatingActionButton",
        "LargeFloatingActionButton",
        "ExtendedFloatingActionButton",
        "Checkbox",
        "TriStateCheckbox",
        "Switch",
        "RadioButton",
        "AssistChip",
        "ElevatedAssistChip",
        "FilterChip",
        "ElevatedFilterChip",
        "InputChip",
        "SuggestionChip",
        "ElevatedSuggestionChip",
    )

    val TAP_TARGET_M3_OVERLOAD_CONTROLS: Set<String> = setOf(
        "Card",
        "ElevatedCard",
        "OutlinedCard",
        "Surface",
    )

    val TAP_TARGET_MODIFIER_FQNS: Set<String> = setOf(
        "${ComposePackages.FOUNDATION}.clickable",
        "${ComposePackages.FOUNDATION}.combinedClickable",
        "${ComposePackages.FOUNDATION_SELECTION}.toggleable",
        "${ComposePackages.FOUNDATION_SELECTION}.selectable",
    )

    val SIZE_MODIFIER_FQNS: Set<String> = setOf(
        "${ComposePackages.FOUNDATION_LAYOUT}.size",
        "${ComposePackages.FOUNDATION_LAYOUT}.width",
        "${ComposePackages.FOUNDATION_LAYOUT}.height",
        "${ComposePackages.FOUNDATION_LAYOUT}.requiredSize",
        "${ComposePackages.FOUNDATION_LAYOUT}.requiredWidth",
        "${ComposePackages.FOUNDATION_LAYOUT}.requiredHeight",
        "${ComposePackages.FOUNDATION_LAYOUT}.sizeIn",
    )
}

internal fun KaSession.resolvedCallableFqName(call: KtCallElement): String? {
    val resolved = call.resolveSuccessfulCall() as? KaCallableMemberCall<*, *> ?: return null
    val symbol = resolved.partiallyAppliedSymbol.signature.symbol
    symbol.callableId?.asSingleFqName()?.asString()?.let { return it }
    if (symbol is KaConstructorSymbol) {
        return symbol.containingClassId?.asSingleFqName()?.asString()
    }
    return null
}

internal fun KaSession.resolvedReferenceFqName(ref: KtReferenceExpression): String? {
    val symbols = ref.references.filterIsInstance<KtReference>().flatMap { it.resolveToSymbols() }
    val symbol: KaSymbol = symbols.firstOrNull() ?: return null
    return when (symbol) {
        is KaPropertySymbol -> symbol.callableId?.asSingleFqName()?.asString()
        is KaEnumEntrySymbol -> symbol.callableId?.asSingleFqName()?.asString()
        is KaClassLikeSymbol -> symbol.classId?.asSingleFqName()?.asString()
        else -> null
    }
}

internal fun KaSession.resolvedExpressionTypeFqName(expr: KtExpression): String? {
    val type = expr.expressionType as? KaClassType ?: return null
    return type.classId.asSingleFqName().asString()
}
