package ui

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

private class LocalTextStyle(val fontSize: Int)

@Composable
fun NoInlineTextStylePassing() {
    Text("Hello", style = AppTypography.Body)
    val local = LocalTextStyle(fontSize = 12)
}

@Composable
fun NoInlineTextStyleFailing() {
    val style = TextStyle(fontSize = 16.sp)
    Text("Size", fontSize = 16.sp)
    Text("Weight", fontWeight = FontWeight.Bold)
    Text("Family", fontFamily = FontFamily.SansSerif)
}
