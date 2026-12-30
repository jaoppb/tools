package ui

import androidx.compose.ui.graphics.Color

private class LocalColor(val hex: Long)

private fun localColorExample() {
    val c = LocalColor(0xFF123456)
}

fun noRawColorPassing(): List<Color> = listOf(
    Color(0xFF0A0A0A),
    Color(0xFFF18522),
    Color.Transparent,
    Color.Unspecified,
)

fun noRawColorFailing(): List<Color> = listOf(
    Color(0xFF123456),
    Color(255, 0, 0),
    Color(1f, 0f, 0f),
    Color.Red,
)
