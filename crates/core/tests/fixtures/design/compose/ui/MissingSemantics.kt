package ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

@Composable
fun MissingSemanticsPassing() {
    Box(Modifier.size(48.dp).clickable(role = Role.Button) {})
    Box(Modifier.size(48.dp).clickable(onClickLabel = "Open") {})
    Box(Modifier.size(48.dp).clickable {}.semantics { contentDescription = "Open" })
    Box(Modifier.size(48.dp).clickable {}.semantics { role = Role.Button })
    Box(Modifier.size(48.dp).clickable(role = Role.Button) {}) {
        Icon(contentDescription = "Close")
    }
}

@Composable
fun MissingSemanticsFailing() {
    Box(Modifier.size(48.dp).clickable {})
    Box(Modifier.size(48.dp).combinedClickable {})
    Box(Modifier.size(48.dp).clickable(role = Role.Button) {}) {
        Icon(contentDescription = null)
    }
    Box(Modifier.size(48.dp).clickable(role = Role.Button) {}) {
        Image(contentDescription = null)
    }
}
