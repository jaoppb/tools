package ui

import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import ui.atoms.AppButton

@Composable
private fun Button(label: String) {}

@Composable
fun AtomsLocationPassing() {
    AppButton(onClick = {})
    Text("Allowed M3")
    Scaffold {}
    Icon(contentDescription = "Allowed M3")
    // Local homonym outside androidx.compose.material3
    Button("local")
}

@Composable
fun AtomsLocationFailing() {
    Button(onClick = {}) {}
    Card {}
    Surface {}
    Checkbox(checked = true, onCheckedChange = {})
}
