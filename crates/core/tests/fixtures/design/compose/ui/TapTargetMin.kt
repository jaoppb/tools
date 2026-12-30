package ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import ui.atoms.AppButton

@Composable
private fun CustomChip(onClick: () -> Unit, modifier: Modifier = Modifier) {}

@Composable
fun TapTargetMinPassing() {
    Box(Modifier.size(44.dp).clickable(role = Role.Button) {})
    Button(onClick = {}, modifier = Modifier.height(48.dp)) {}
    // Non-clickable Card and Surface are not tap targets
    Card(modifier = Modifier.size(32.dp)) {}
    Surface(modifier = Modifier.size(32.dp)) {}
    // Outside closed list
    CustomChip(onClick = {}, modifier = Modifier.size(20.dp))
}

@Composable
fun TapTargetMinFailing() {
    Box(Modifier.size(32.dp).clickable(role = Role.Button) {})
    Box(Modifier.clickable(role = Role.Button) {}.height(24.dp))
    Box(Modifier.width(40.dp).combinedClickable(role = Role.Button) {})
    Box(Modifier.requiredSize(36.dp).toggleable(value = true, role = Role.Switch) {})
    Box(Modifier.sizeIn(minWidth = 40.dp, minHeight = 40.dp).selectable(selected = true, role = Role.Tab) {})
    Button(onClick = {}, modifier = Modifier.height(36.dp)) {}
    Card(onClick = {}, modifier = Modifier.size(40.dp)) {}
    Surface(onClick = {}, modifier = Modifier.requiredHeight(40.dp)) {}
}
