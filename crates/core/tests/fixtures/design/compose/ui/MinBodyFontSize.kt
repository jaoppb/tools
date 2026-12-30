package ui

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.sp

@Composable
fun MinBodyFontSizePassing() {
    Text("Body", fontSize = 14.sp)
    Text("BodyLarge", fontSize = 16.sp)
    val style = TextStyle(fontSize = 14.sp)
}

@Composable
fun MinBodyFontSizeFailing() {
    Text("Small", fontSize = 12.sp)
    val style = TextStyle(fontSize = 10.sp)
}
