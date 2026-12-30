package androidx.compose.ui.semantics

import androidx.compose.ui.Modifier

class Role private constructor() {
    companion object {
        val Button = Role()
        val Checkbox = Role()
        val Switch = Role()
        val RadioButton = Role()
        val Tab = Role()
        val Image = Role()
    }
}

interface SemanticsPropertyReceiver {
    var contentDescription: String
    var role: Role
}

fun Modifier.semantics(
    mergeDescendants: Boolean = false,
    properties: SemanticsPropertyReceiver.() -> Unit,
): Modifier = this
